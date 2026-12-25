//! Sends signed requests to one service, and turns its answers into results.

use std::{
    collections::HashMap,
    error::Error as _,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use bytes::Bytes;
use futures_util::stream;
use reqwest::{Body, Method, Response, StatusCode, Url};

use super::{
    S3Options,
    sign::{self, Signed},
    xml::{self, Node},
};
use crate::{Error, Result, Secret, error::io_text};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long a request may go on without sending anything or getting an answer.
const STALLED: Duration = Duration::from_secs(60);
const RETRIES: u32 = 3;
/// Bytes given to the network at a time, which is how exact the progress is.
const CHUNK: usize = 64 * 1024;
/// A list of 1000 long names is far smaller.
const MAX_ANSWER: usize = 16 << 20;
const DEFAULT_REGION: &str = "us-east-1";

pub struct Client {
    http: reqwest::Client,
    /// Of another service than Amazon's, such as `https://example.com:9000`.
    endpoint: Option<String>,
    pub amazon: bool,
    key_id: String,
    secret: Secret,
    region: String,
    /// Buckets that turned out to be in another region.
    regions: Mutex<HashMap<String, String>>,
    /// The service has answered before, so a failure is likely to pass. A wrong address does not.
    answered: AtomicBool,
}

pub struct Request<'a> {
    method: Method,
    bucket: &'a str,
    key: &'a str,
    query: Vec<(&'static str, String)>,
    headers: Vec<(String, String)>,
    body: Bytes,
    count: Option<Arc<AtomicU64>>,
}

impl<'a> Request<'a> {
    pub fn new(method: Method, bucket: &'a str, key: &'a str) -> Self {
        Self { method, bucket, key, query: Vec::new(), headers: Vec::new(), body: Bytes::new(), count: None }
    }

    pub fn query(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.query.push((name, value.into()));
        self
    }

    /// `name` is in lower case.
    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn body(mut self, body: Bytes) -> Self {
        self.body = body;
        self
    }

    /// Adds the bytes of the body to `count` as they are sent.
    pub fn count(mut self, count: Arc<AtomicU64>) -> Self {
        self.count = Some(count);
        self
    }

    fn path(&self) -> String {
        format!("/{}/{}", self.bucket, self.key)
    }
}

pub fn encode(text: &str, keep_slash: bool) -> String {
    let mut encoded = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => encoded.push(byte.into()),
            b'/' if keep_slash => encoded.push('/'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }
    encoded
}

/// Undoes the encoding of names in a list, where a space may be a `+`.
pub fn decode(text: &str) -> String {
    let digit = |at: usize| text.as_bytes().get(at).and_then(|byte| (*byte as char).to_digit(16));
    let mut bytes = Vec::with_capacity(text.len());
    let mut at = 0;
    while let Some(&byte) = text.as_bytes().get(at) {
        at += 1;
        match (byte, digit(at), digit(at + 1)) {
            (b'%', Some(high), Some(low)) => {
                bytes.push((high * 16 + low) as u8);
                at += 2;
            }
            (b'+', ..) => bytes.push(b' '),
            _ => bytes.push(byte),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// The pause before try number `failures` + 1.
pub fn pause(failures: u32) -> Duration {
    Duration::from_millis(200 << failures.min(5)).mul_f64(rand::random_range(0.5..1.0))
}

/// The region becomes a part of the address.
fn is_region(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// The region in an address of Amazon S3, such as `s3.eu-central-1.amazonaws.com`.
fn region_in(host: &str) -> Option<&str> {
    let region = host.strip_suffix(".amazonaws.com")?.rsplit('.').next()?;
    (region != "s3" && is_region(region)).then_some(region)
}

impl Client {
    /// Also returns the bucket to open, which may be a part of the address.
    pub fn new(options: S3Options) -> Result<(Self, String)> {
        let invalid = || Error::S3("the address of the service is not valid".into());
        let typed = options.endpoint.trim().trim_end_matches('/');
        let mut bucket = options.bucket.trim().trim_matches('/').to_owned();
        if bucket.contains('/') {
            return Err(Error::InvalidName(bucket));
        }
        let mut region = options.region.trim().to_owned();
        let mut endpoint = None;
        let mut amazon = true;
        if !typed.is_empty() {
            let full = if typed.contains("://") { typed.to_owned() } else { format!("https://{typed}") };
            let url = Url::parse(&full).map_err(|_| invalid())?;
            let host = url.host_str().ok_or_else(invalid)?.to_owned();
            if !matches!(url.scheme(), "http" | "https") || url.query().is_some() || !url.username().is_empty() {
                return Err(invalid());
            }
            let path = url.path().trim_matches('/');
            if path.contains('/') || (!path.is_empty() && !bucket.is_empty() && path != bucket) {
                return Err(invalid());
            }
            if !path.is_empty() {
                bucket = path.to_owned();
            }
            amazon = host.ends_with(".amazonaws.com");
            if !amazon {
                endpoint = Some(url.origin().ascii_serialization());
            } else if region.is_empty() {
                region = region_in(&host).unwrap_or_default().to_owned();
            }
        }
        if region.is_empty() {
            region = DEFAULT_REGION.into();
        }
        if !is_region(&region) {
            return Err(Error::S3("the region is not valid".into()));
        }
        if rustls::crypto::CryptoProvider::get_default().is_none() {
            // The updater of the app uses the same one.
            #[allow(deprecated)]
            let _ = rustls::crypto::ring::default_provider().install_default();
        }
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            // A request is signed for one address.
            .redirect(reqwest::redirect::Policy::none())
            .user_agent("Butterfile")
            .build()
            .map_err(|error| network(&error))?;
        let client = Self {
            http,
            endpoint,
            amazon,
            key_id: options.key_id.trim().to_owned(),
            secret: Secret::new(options.secret.expose().trim()),
            region,
            regions: Mutex::default(),
            answered: AtomicBool::new(false),
        };
        Ok((client, bucket))
    }

    fn region(&self, bucket: &str) -> String {
        self.regions.lock().unwrap().get(bucket).unwrap_or(&self.region).clone()
    }

    /// The start of the address, and the path in it.
    fn address(&self, region: &str, bucket: &str, key: &str) -> (String, String) {
        let key = encode(key, true);
        let base = match &self.endpoint {
            Some(endpoint) => endpoint.clone(),
            // The certificate of Amazon does not cover bucket names with a dot in them.
            None if !bucket.is_empty() && !bucket.contains('.') => {
                return (format!("https://{}.s3.{region}.amazonaws.com", encode(bucket, false)), format!("/{key}"));
            }
            None => format!("https://s3.{region}.amazonaws.com"),
        };
        let path = match (bucket, key.as_str()) {
            ("", _) => "/".into(),
            (bucket, "") => format!("/{}", encode(bucket, false)),
            (bucket, key) => format!("/{}/{key}", encode(bucket, false)),
        };
        (base, path)
    }

    fn build(&self, request: &Request, region: &str) -> Result<reqwest::Request> {
        let (base, path) = self.address(region, request.bucket, request.key);
        let mut query: Vec<String> =
            request.query.iter().map(|(name, value)| format!("{name}={}", encode(value, false))).collect();
        query.sort();
        let query = query.join("&");
        let mark = if query.is_empty() { "" } else { "?" };
        let url = Url::parse(&format!("{base}{path}{mark}{query}"))
            .map_err(|_| Error::S3("the address of the service is not valid".into()))?;
        // A name such as "a/../b" would lead to another file.
        if url.path() != path {
            return Err(Error::InvalidName(request.key.into()));
        }

        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let stamp = sign::stamp(now);
        let body_hash = sign::sha256(&request.body);
        let host = url.host_str().unwrap_or_default();
        let host = url.port().map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"));
        let mut headers = request.headers.clone();
        headers.push(("host".into(), host));
        headers.push(("x-amz-content-sha256".into(), body_hash.clone()));
        headers.push(("x-amz-date".into(), stamp.clone()));
        headers.sort();
        let signed = Signed {
            method: request.method.as_str(),
            path: &path,
            query: &query,
            headers: &headers,
            body_hash: &body_hash,
            region,
            stamp: &stamp,
        };
        let authorization = sign::authorization(&signed, &self.key_id, &self.secret);

        let mut built = self.http.request(request.method.clone(), url).header("authorization", authorization);
        for (name, value) in headers.iter().filter(|(name, _)| name != "host") {
            built = built.header(name, value);
        }
        if matches!(request.method, Method::PUT | Method::POST) {
            built = built.header("content-length", request.body.len());
        }
        if let (Some(count), false) = (&request.count, request.body.is_empty()) {
            let state = (request.body.clone(), count.clone());
            let chunks = stream::unfold(state, |(mut left, count)| async move {
                if left.is_empty() {
                    return None;
                }
                let chunk = left.split_to(left.len().min(CHUNK));
                count.fetch_add(chunk.len() as u64, Ordering::Relaxed);
                Some((Ok::<_, std::io::Error>(chunk), (left, count)))
            });
            built = built.body(Body::wrap_stream(chunks));
        } else if !request.body.is_empty() {
            built = built.body(request.body.clone());
        }
        built.build().map_err(|error| network(&error))
    }

    /// Returns only successful answers. Tries again if the network or the service fails.
    pub async fn send(&self, request: &Request<'_>) -> Result<Response> {
        let mut failures = 0;
        let mut moved = false;
        loop {
            let region = self.region(request.bucket);
            let count = request.count.clone().unwrap_or_default();
            // Bytes of this try alone, so that a failed one can be taken back.
            let own = Arc::new(AtomicU64::new(0));
            let this = Request {
                method: request.method.clone(),
                query: request.query.clone(),
                headers: request.headers.clone(),
                body: request.body.clone(),
                count: Some(own.clone()),
                ..*request
            };
            let mut counted = 0;
            let mut answer = std::pin::pin!(self.http.execute(self.build(&this, &region)?));
            let mut quiet = Duration::ZERO;
            const TICK: Duration = Duration::from_millis(50);
            let answer = loop {
                let answer = tokio::time::timeout(TICK, &mut answer).await;
                let now = own.load(Ordering::Relaxed);
                count.fetch_add(now - counted, Ordering::Relaxed);
                quiet = if now == counted { quiet + TICK } else { Duration::ZERO };
                counted = now;
                match answer {
                    Ok(answer) => break answer.map_err(|error| network(&error)),
                    Err(_) if quiet >= STALLED => break Err(Error::Timeout(STALLED.as_secs())),
                    Err(_) => {}
                }
            };
            if answer.is_ok() {
                self.answered.store(true, Ordering::Relaxed);
            }
            let (error, again) = match answer {
                Ok(answer) if answer.status().is_success() => return Ok(answer),
                Ok(answer) => {
                    let status = answer.status();
                    let (error, real) = refusal(answer, request).await;
                    if let Some(real) = real.filter(|real| !moved && *real != region && is_region(real)) {
                        self.regions.lock().unwrap().insert(request.bucket.into(), real);
                        moved = true;
                        count.fetch_sub(counted, Ordering::Relaxed);
                        continue;
                    }
                    (error, status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS)
                }
                Err(error) => (error, self.answered.load(Ordering::Relaxed)),
            };
            failures += 1;
            if !again || failures > RETRIES {
                return Err(error);
            }
            count.fetch_sub(counted, Ordering::Relaxed);
            tokio::time::sleep(pause(failures)).await;
        }
    }
}

async fn text(mut answer: Response) -> Result<String> {
    let mut content = Vec::new();
    loop {
        let chunk = tokio::time::timeout(STALLED, answer.chunk())
            .await
            .map_err(|_| Error::Timeout(STALLED.as_secs()))?
            .map_err(|error| network(&error))?;
        match chunk {
            Some(chunk) if content.len() + chunk.len() <= MAX_ANSWER => content.extend_from_slice(&chunk),
            Some(_) => return Err(Error::S3("the answer of the service is too long".into())),
            None => return Ok(String::from_utf8_lossy(&content).into_owned()),
        }
    }
}

/// The document in a successful answer. A long operation can still fail after that answer began.
pub async fn xml(answer: Response) -> Result<Node> {
    let node = xml::parse(&text(answer).await?)?;
    if node.name == "Error" { Err(explain(StatusCode::OK, &node, "")) } else { Ok(node) }
}

/// The error in an answer, and the region of the bucket if the answer names it.
async fn refusal(answer: Response, request: &Request<'_>) -> (Error, Option<String>) {
    let status = answer.status();
    let region = answer.headers().get("x-amz-bucket-region").and_then(|region| region.to_str().ok()).map(str::to_owned);
    let node = text(answer).await.ok().and_then(|text| xml::parse(&text).ok()).unwrap_or_default();
    let region = region.or_else(|| Some(node.text_of("Region").to_owned()).filter(|region| !region.is_empty()));
    (explain(status, &node, &request.path()), region)
}

fn explain(status: StatusCode, node: &Node, path: &str) -> Error {
    let message = node.text_of("Message").trim().trim_end_matches('.');
    match (node.text_of("Code"), status.as_u16()) {
        ("InvalidAccessKeyId", _) => Error::AccessKey("the service does not know this access key"),
        ("SignatureDoesNotMatch", _) => Error::AccessKey("the secret key is wrong"),
        ("ExpiredToken" | "InvalidToken", _) => Error::AccessKey("it needs a session token, or is no longer valid"),
        ("RequestTimeTooSkewed", _) => Error::S3("the clock of this computer is wrong".into()),
        ("InvalidObjectState", _) => Error::S3("the file is archived and has to be restored first".into()),
        ("NoSuchUpload", _) => Error::S3("the upload was stopped by the service".into()),
        ("NoSuchBucket", _) => Error::NotFound(path.split('/').take(2).collect::<Vec<_>>().join("/")),
        (_, 404) => Error::NotFound(path.into()),
        (_, 403) => Error::PermissionDenied(path.into()),
        (_, 412) => Error::AlreadyExists(path.into()),
        ("", code) => Error::S3(format!("the service answered with error {code}")),
        (code, _) if message.is_empty() => Error::S3(code.into()),
        _ => Error::S3(message.into()),
    }
}

/// Describes a failure of the network without the address, which may hold names of files.
pub fn network(error: &reqwest::Error) -> Error {
    let mut deepest: &dyn std::error::Error = error;
    let mut dns = false;
    let mut source = error.source();
    while let Some(inner) = source {
        dns |= inner.to_string().starts_with("dns error");
        if let Some(io) = inner.downcast_ref::<std::io::Error>()
            && io.raw_os_error().is_some()
        {
            return Error::S3(if dns { "the server address was not found".into() } else { io_text(io) });
        }
        deepest = inner;
        source = inner.source();
    }
    if dns {
        return Error::S3("the server address was not found".into());
    }
    if error.is_timeout() {
        return Error::Timeout(CONNECT_TIMEOUT.as_secs());
    }
    if std::ptr::addr_eq(deepest, error) {
        return Error::S3("the request could not be sent".into());
    }
    Error::S3(deepest.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(endpoint: &str, region: &str, bucket: &str) -> Result<(Client, String)> {
        let (key_id, secret) = ("id".into(), Secret::new("secret"));
        Client::new(S3Options { endpoint: endpoint.into(), region: region.into(), bucket: bucket.into(), key_id, secret })
    }

    #[test]
    fn addresses() {
        for (endpoint, region, bucket, expected) in [
            ("", "", "photos", "https://photos.s3.us-east-1.amazonaws.com/a%20b/%C3%A7%2B1"),
            ("", "eu-central-1", "my.site", "https://s3.eu-central-1.amazonaws.com/my.site/a%20b/%C3%A7%2B1"),
            ("s3.eu-west-1.amazonaws.com", "", "photos", "https://photos.s3.eu-west-1.amazonaws.com/a%20b/%C3%A7%2B1"),
            ("example.com/", "", "photos", "https://example.com/photos/a%20b/%C3%A7%2B1"),
            ("http://localhost:9000/photos", "", "", "http://localhost:9000/photos/a%20b/%C3%A7%2B1"),
        ] {
            let (client, bucket) = client(endpoint, region, bucket).unwrap();
            let request = Request::new(Method::GET, &bucket, "a b/ç+1");
            assert_eq!(client.build(&request, &client.region(&bucket)).unwrap().url().as_str(), expected);
        }
        for (endpoint, region, bucket) in
            [("ftp://example.com", "", ""), ("https://a/b/c", "", ""), ("", "evil.com/", ""), ("", "", "a/b"), ("a b", "", "")]
        {
            assert!(client(endpoint, region, bucket).is_err(), "{endpoint} {region} {bucket}");
        }
    }

    #[test]
    fn keys_that_are_no_paths_are_refused() {
        let (client, _) = client("", "", "b").unwrap();
        for key in ["a/../b", "..", "./a"] {
            assert!(client.build(&Request::new(Method::DELETE, "b", key), "us-east-1").is_err(), "{key}");
        }
        assert!(client.build(&Request::new(Method::DELETE, "b", "a//b"), "us-east-1").is_ok());
    }

    #[test]
    fn names_in_lists() {
        assert_eq!(decode("a+b%2B%C3%A7%"), "a b+ç%");
    }
}
