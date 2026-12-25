//! A small S3 service on 127.0.0.1 that keeps its files in memory. It checks the signature of each
//! request against what really arrived.

use std::{
    collections::{BTreeMap, HashMap},
    io,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use rand::RngExt;
use ring::{digest, hmac};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream},
    task::JoinHandle,
};

pub const BUCKET: &str = "demo-files";
pub const REGION: &str = "eu-central-1";
/// Objects in one page of a list, however many are asked for.
const PAGE: usize = 100;

type Headers = BTreeMap<String, String>;

#[derive(Clone)]
pub struct Object {
    pub content: Arc<Vec<u8>>,
    pub headers: Headers,
    pub modified: u64,
}

#[derive(Default)]
pub struct State {
    pub objects: BTreeMap<String, Object>,
    /// Unfinished uploads: the headers of the file, and its pieces.
    pub uploads: HashMap<String, (Headers, BTreeMap<u32, Vec<u8>>)>,
    /// Refuses to list the buckets, like a key that is limited to one of them.
    pub no_bucket_list: bool,
    /// Answers this many requests with an error of the service.
    pub failures: usize,
    /// Breaks off this many downloads in the middle.
    pub cuts: usize,
    /// Method and path of all requests.
    pub log: Vec<String>,
}

pub struct S3Server {
    pub address: SocketAddr,
    pub key_id: String,
    pub secret: String,
    pub state: Arc<Mutex<State>>,
    task: JoinHandle<()>,
}

struct Call {
    method: String,
    path: String,
    query: BTreeMap<String, String>,
    headers: Headers,
    body: Vec<u8>,
}

struct Reply {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes.as_ref().iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sha256(content: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, content))
}

fn tag(content: &[u8]) -> String {
    format!("\"{}\"", &sha256(content)[..32])
}

fn decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, more @ ..] = rest {
        rest = more;
        if *first == b'%' && more.len() >= 2 {
            bytes.push(u8::from_str_radix(std::str::from_utf8(&more[..2]).unwrap(), 16).unwrap());
            rest = &more[2..];
        } else {
            bytes.push(*first);
        }
    }
    String::from_utf8(bytes).unwrap()
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b' ' => "+".into(),
            b if b.is_ascii_alphanumeric() || b"-._/*".contains(&b) => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        })
        .collect()
}

fn date(seconds: u64) -> String {
    // Only the time of day matters to the tests; the day is counted in years of 365 days from 2025.
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let mut days = days.saturating_sub(20_089);
    let mut year = 2025;
    let leap = |year: u64| year.is_multiple_of(4);
    while days >= 365 + u64::from(leap(year)) {
        days -= 365 + u64::from(leap(year));
        year += 1;
    }
    let mut month = 0;
    let lengths = [31, 28 + u64::from(leap(year)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    while days >= lengths[month] {
        days -= lengths[month];
        month += 1;
    }
    format!("{year}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z", month + 1, days + 1, rest / 3600, rest / 60 % 60, rest % 60)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn xml(body: String) -> Reply {
    let body = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{body}").into_bytes();
    Reply { status: 200, headers: vec![("content-type".into(), "application/xml".into())], body }
}

fn error(status: u16, code: &str) -> Reply {
    Reply { status, ..xml(format!("<Error><Code>{code}</Code><Message>Test: {code}.</Message></Error>")) }
}

fn empty(status: u16) -> Reply {
    Reply { status, headers: Vec::new(), body: Vec::new() }
}

/// What of the headers of an upload belongs to the file.
fn kept(headers: &Headers) -> Headers {
    let kept = |name: &str| matches!(name, "content-type" | "cache-control") || name.starts_with("x-amz-meta-");
    headers.iter().filter(|(name, _)| kept(name)).map(|(name, value)| (name.clone(), value.clone())).collect()
}

impl S3Server {
    pub async fn start(port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", port)).await?;
        let random = |length| rand::rng().sample_iter(rand::distr::Alphanumeric).take(length).map(char::from).collect();
        let (key_id, secret): (String, String) = (random(20), random(40));
        let state = Arc::new(Mutex::new(State::default()));
        let address = listener.local_addr()?;
        let (served, keys) = (state.clone(), (key_id.clone(), secret.clone()));
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let _ = stream.set_nodelay(true);
                tokio::spawn(serve(stream, served.clone(), keys.clone()));
            }
        });
        Ok(Self { address, key_id, secret, state, task })
    }

    pub fn put(&self, key: &str, content: impl Into<Vec<u8>>) {
        let object = Object { content: Arc::new(content.into()), headers: BTreeMap::new(), modified: now() };
        self.state.lock().unwrap().objects.insert(key.into(), object);
    }

    pub fn keys(&self) -> Vec<String> {
        self.state.lock().unwrap().objects.keys().cloned().collect()
    }
}

impl Drop for S3Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn serve(stream: TcpStream, state: Arc<Mutex<State>>, keys: (String, String)) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    loop {
        let mut head = Vec::new();
        loop {
            let mut line = String::new();
            if stream.read_line(&mut line).await? == 0 {
                return Ok(());
            }
            let line = line.trim_end();
            if line.is_empty() {
                break;
            }
            head.push(line.to_owned());
        }
        let mut first = head[0].split(' ');
        let (method, target) = (first.next().unwrap().to_owned(), first.next().unwrap());
        let (path, raw_query) = target.split_once('?').unwrap_or((target, ""));
        let headers: Headers = head[1..]
            .iter()
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.to_ascii_lowercase(), value.trim().to_owned()))
            .collect();
        let length = headers.get("content-length").and_then(|n| n.parse().ok()).unwrap_or(0);
        let mut body = vec![0; length];
        stream.read_exact(&mut body).await?;

        let signed = check(&method, path, raw_query, &headers, &body, &keys);
        let query = raw_query
            .split('&')
            .filter(|part| !part.is_empty())
            .map(|part| part.split_once('=').unwrap_or((part, "")))
            .map(|(name, value)| (decode(name), decode(value)))
            .collect();
        let call = Call { method, path: decode(path), query, headers, body };
        let (reply, cut) = {
            let mut state = state.lock().unwrap();
            state.log.push(format!("{} {}", call.method, call.path));
            if state.failures > 0 {
                state.failures -= 1;
                (error(503, "SlowDown"), false)
            } else if let Err(refused) = signed {
                (refused, false)
            } else {
                let reply = answer(&mut state, &call);
                let cut = state.cuts > 0 && call.method == "GET" && reply.body.len() > 1 << 20;
                state.cuts -= usize::from(cut);
                (reply, cut)
            }
        };
        let mut text = format!("HTTP/1.1 {} Test\r\n", reply.status);
        if !reply.headers.iter().any(|(name, _)| name == "content-length") {
            text += &format!("content-length: {}\r\n", reply.body.len());
        }
        for (name, value) in &reply.headers {
            text += &format!("{name}: {value}\r\n");
        }
        stream.write_all(format!("{text}\r\n").as_bytes()).await?;
        let sent = if cut { reply.body.len() / 2 } else { reply.body.len() };
        if call.method != "HEAD" {
            stream.write_all(&reply.body[..sent]).await?;
        }
        stream.flush().await?;
        if cut {
            return Ok(());
        }
    }
}

fn check(
    method: &str,
    path: &str,
    query: &str,
    headers: &Headers,
    body: &[u8],
    (key_id, secret): &(String, String),
) -> Result<(), Reply> {
    let denied = || error(403, "AccessDenied");
    let field = |name: &str| {
        let (_, rest) = headers.get("authorization")?.split_once(&format!("{name}="))?;
        Some(rest.split(',').next().unwrap_or_default().to_owned())
    };
    let (Some(credential), Some(names), Some(signature)) = (field("Credential"), field("SignedHeaders"), field("Signature"))
    else {
        return Err(denied());
    };
    let (used, scope) = credential.split_once('/').ok_or_else(denied)?;
    if used != key_id {
        return Err(error(403, "InvalidAccessKeyId"));
    }
    let [day, region, ..] = scope.split('/').collect::<Vec<_>>()[..] else { return Err(denied()) };
    if region != REGION {
        let mut wrong = error(400, "AuthorizationHeaderMalformed");
        wrong.body = String::from_utf8(wrong.body).unwrap().replace("</Error>", &format!("<Region>{REGION}</Region></Error>")).into();
        return Err(wrong);
    }
    let hash = headers.get("x-amz-content-sha256").ok_or_else(denied)?;
    if *hash != sha256(body) {
        return Err(error(400, "XAmzContentSHA256Mismatch"));
    }
    // Everything that changes what happens has to be signed.
    let unsigned = |name: &&String| {
        (name.starts_with("x-amz-") || name.starts_with("if-") || *name == "host") && !names.split(';').any(|n| n == name.as_str())
    };
    if headers.keys().any(|name| unsigned(&name)) {
        return Err(denied());
    }
    let mut lines = String::new();
    for name in names.split(';') {
        lines += &format!("{name}:{}\n", headers.get(name).ok_or_else(denied)?);
    }
    let canonical = format!("{method}\n{path}\n{query}\n{lines}\n{names}\n{hash}");
    let stamp = headers.get("x-amz-date").ok_or_else(denied)?;
    let text = format!("AWS4-HMAC-SHA256\n{stamp}\n{scope}\n{}", sha256(canonical.as_bytes()));
    let sign = |key: &[u8], data: &str| hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, key), data.as_bytes());
    let mut key = sign(format!("AWS4{secret}").as_bytes(), day);
    for part in [region, "s3", "aws4_request"] {
        key = sign(key.as_ref(), part);
    }
    if hex(sign(key.as_ref(), &text)) == signature { Ok(()) } else { Err(error(403, "SignatureDoesNotMatch")) }
}

fn answer(state: &mut State, call: &Call) -> Reply {
    let path = &call.path[1..];
    let (bucket, key) = path.split_once('/').unwrap_or((path, ""));
    if bucket.is_empty() {
        if state.no_bucket_list {
            return error(403, "AccessDenied");
        }
        return xml(format!(
            "<ListAllMyBucketsResult><Buckets><Bucket><Name>{BUCKET}</Name><CreationDate>2025-01-02T03:04:05.000Z</CreationDate></Bucket></Buckets></ListAllMyBucketsResult>"
        ));
    }
    if bucket != BUCKET {
        return error(404, "NoSuchBucket");
    }
    let has = |name: &str| call.query.contains_key(name);
    let header = |name: &str| call.headers.get(name);
    let refused = header("if-none-match").is_some() && state.objects.contains_key(key);
    match call.method.as_str() {
        "GET" if key.is_empty() => list(state, call),
        "GET" | "HEAD" => {
            let Some(object) = state.objects.get(key) else { return error(404, "NoSuchKey") };
            let tag = tag(&object.content);
            if header("if-match").is_some_and(|wanted| *wanted != tag) {
                return error(412, "PreconditionFailed");
            }
            let mut headers: Vec<_> = object.headers.clone().into_iter().collect();
            headers.push(("etag".into(), tag));
            let from = header("range").and_then(|r| r.strip_prefix("bytes=")?.strip_suffix('-')?.parse::<usize>().ok());
            match from {
                Some(from) if from >= object.content.len() => error(416, "InvalidRange"),
                Some(from) => Reply { status: 206, headers, body: object.content[from..].to_vec() },
                None => Reply { status: 200, headers, body: object.content.to_vec() },
            }
        }
        "PUT" if has("partNumber") => {
            let Some((_, parts)) = state.uploads.get_mut(&call.query["uploadId"]) else { return error(404, "NoSuchUpload") };
            parts.insert(call.query["partNumber"].parse().unwrap(), call.body.clone());
            Reply { headers: vec![("etag".into(), tag(&call.body))], ..empty(200) }
        }
        "PUT" if refused => error(412, "PreconditionFailed"),
        "PUT" => {
            let object = match header("x-amz-copy-source") {
                Some(source) => {
                    let source = decode(source);
                    let from = source.trim_start_matches('/').split_once('/').unwrap().1;
                    let Some(object) = state.objects.get(from) else { return error(404, "NoSuchKey") };
                    Object { modified: now(), ..object.clone() }
                }
                None => Object { content: Arc::new(call.body.clone()), headers: kept(&call.headers), modified: now() },
            };
            state.objects.insert(key.into(), object);
            if header("x-amz-copy-source").is_some() { xml("<CopyObjectResult/>".into()) } else { empty(200) }
        }
        "POST" if has("uploads") => {
            let id = format!("up/{}+", state.log.len());
            state.uploads.insert(id.clone(), (kept(&call.headers), BTreeMap::new()));
            xml(format!("<InitiateMultipartUploadResult><UploadId>{id}</UploadId></InitiateMultipartUploadResult>"))
        }
        "POST" if refused => error(412, "PreconditionFailed"),
        "POST" => {
            let Some((headers, parts)) = state.uploads.remove(&call.query["uploadId"]) else { return error(404, "NoSuchUpload") };
            let list = String::from_utf8_lossy(&call.body);
            let expected: String = parts
                .iter()
                .map(|(n, part)| format!("<Part><PartNumber>{n}</PartNumber><ETag>{}</ETag></Part>", tag(part).replace('"', "&quot;")))
                .collect();
            if list != format!("<CompleteMultipartUpload>{expected}</CompleteMultipartUpload>") {
                return error(400, "InvalidPart");
            }
            let last = parts.len();
            if parts.values().take(last - 1).any(|part| part.len() < 5 << 20) {
                return error(400, "EntityTooSmall");
            }
            let content = Arc::new(parts.into_values().flatten().collect());
            state.objects.insert(key.into(), Object { content, headers, modified: now() });
            xml("<CompleteMultipartUploadResult/>".into())
        }
        "DELETE" => {
            match call.query.get("uploadId") {
                Some(id) => drop(state.uploads.remove(id)),
                None => drop(state.objects.remove(key)),
            }
            empty(204)
        }
        _ => error(501, "NotImplemented"),
    }
}

fn list(state: &State, call: &Call) -> Reply {
    let text = |name: &str| call.query.get(name).map(String::as_str).unwrap_or_default();
    let (prefix, delimiter, after) = (text("prefix"), text("delimiter"), text("continuation-token"));
    let max = text("max-keys").parse().unwrap_or(PAGE).min(PAGE);
    let (mut body, mut count, mut last, mut more) = (String::new(), 0, String::new(), false);
    for (key, object) in state.objects.range(prefix.to_owned()..).take_while(|(key, _)| key.starts_with(prefix)) {
        let folder = (!delimiter.is_empty())
            .then(|| key[prefix.len()..].find(delimiter).map(|at| &key[..prefix.len() + at + 1]))
            .flatten();
        let shown = folder.unwrap_or(key);
        if shown <= after || shown == last {
            continue;
        }
        if count == max {
            more = true;
            break;
        }
        count += 1;
        last = shown.to_owned();
        body += &match folder {
            Some(folder) => format!("<CommonPrefixes><Prefix>{}</Prefix></CommonPrefixes>", encode(folder)),
            None => format!(
                "<Contents><Key>{}</Key><LastModified>{}</LastModified><Size>{}</Size><StorageClass>STANDARD</StorageClass></Contents>",
                encode(key),
                date(object.modified),
                object.content.len()
            ),
        };
    }
    if more {
        body += &format!("<NextContinuationToken>{last}</NextContinuationToken>");
    }
    xml(format!(
        "<ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\"><EncodingType>url</EncodingType><IsTruncated>{more}</IsTruncated>{body}</ListBucketResult>"
    ))
}
