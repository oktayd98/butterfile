//! Files in Amazon S3 and in services with the same interface. A path is `/bucket/key`; folders are
//! what S3 calls prefixes, and an empty object whose name ends in `/` keeps an empty folder.

mod client;
mod sign;
mod xml;

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use bytes::Bytes;
use futures_util::{StreamExt, stream, stream::FuturesUnordered};
use reqwest::Method;
use tokio::io::AsyncReadExt;

use self::{client::Request, xml::Node};
use crate::{Entry, EntryKind, Error, Result, Secret, WalkItem, join_remote, storage::UploadStep};

/// Larger files are sent in pieces of this size, a few at a time. They are held in memory so that a
/// piece can be sent again.
const PART: u64 = 8 << 20;
const PARTS_AT_ONCE: usize = 4;
/// S3 takes at most 10,000 pieces.
const MAX_PARTS: u64 = 9_000;
/// S3 copies larger files only in pieces.
const MAX_COPY: u64 = 5 << 30;
const REMOVE_AT_ONCE: usize = 32;
/// How long the next bytes of a file may take.
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const READ_RETRIES: u32 = 3;
const REPORT_EVERY: Duration = Duration::from_millis(100);

#[derive(Debug, Clone)]
pub struct S3Options {
    /// Address of the service; empty for Amazon S3.
    pub endpoint: String,
    /// Found out when empty.
    pub region: String,
    /// The folder to start in. Without it the key must be allowed to list all buckets.
    pub bucket: String,
    pub key_id: String,
    pub secret: Secret,
}

#[derive(Clone)]
pub struct S3 {
    client: Arc<client::Client>,
    bucket: String,
}

#[derive(Debug)]
struct Object {
    key: String,
    size: u64,
    modified: Option<u32>,
    class: String,
}

#[derive(Default)]
struct Page {
    objects: Vec<Object>,
    folders: Vec<String>,
    next: Option<String>,
}

/// The bucket and the key of a path; both can be empty.
fn split(path: &str) -> (&str, &str) {
    let path = path.trim_matches('/');
    path.split_once('/').unwrap_or((path, ""))
}

/// The bucket and the key of a file. There are no files next to the buckets.
fn file(path: &str) -> Result<(&str, &str)> {
    match split(path) {
        (_, "") => Err(Error::Unsupported("this is only possible inside a bucket")),
        (_, key) if key.split('/').any(|part| matches!(part, "" | "." | "..")) => Err(Error::InvalidName(key.into())),
        found => Ok(found),
    }
}

/// The start of all keys in a folder.
fn prefix(key: &str) -> String {
    if key.is_empty() { String::new() } else { format!("{key}/") }
}

fn entry(name: &str, kind: EntryKind, size: u64, modified: Option<u32>) -> Entry {
    Entry { name: name.into(), kind, size, modified, owner: "".into(), group: "".into(), mode: 0 }
}

fn is_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..") && !name.contains('/')
}

impl S3 {
    /// Makes sure that the key works.
    pub async fn connect(options: S3Options) -> Result<Self> {
        let (client, bucket) = client::Client::new(options)?;
        let s3 = Self { client: Arc::new(client), bucket };
        if s3.bucket.is_empty() {
            s3.buckets().await?;
        } else {
            s3.page(&s3.bucket, "", true, None, 1).await?;
        }
        Ok(s3)
    }

    /// The folder to open first.
    pub fn home(&self) -> String {
        format!("/{}", self.bucket)
    }

    async fn buckets(&self) -> Result<Vec<Entry>> {
        let answer = match self.client.send(&Request::new(Method::GET, "", "")).await {
            Err(Error::PermissionDenied(_)) => {
                return Err(Error::S3("this key may not list all buckets; enter a bucket in the server settings".into()));
            }
            answer => client::xml(answer?).await?,
        };
        let buckets = answer.child("Buckets").map(|all| all.all("Bucket")).into_iter().flatten();
        Ok(buckets
            .map(|b| entry(b.text_of("Name"), EntryKind::Dir, 0, sign::parse_time(b.text_of("CreationDate"))))
            .filter(|b| is_name(&b.name))
            .collect())
    }

    async fn page(&self, bucket: &str, prefix: &str, folders: bool, next: Option<&str>, max: usize) -> Result<Page> {
        let mut request = Request::new(Method::GET, bucket, "")
            .query("list-type", "2")
            .query("encoding-type", "url")
            .query("max-keys", max.to_string())
            .query("prefix", prefix);
        if folders {
            request = request.query("delimiter", "/");
        }
        if let Some(next) = next {
            request = request.query("continuation-token", next);
        }
        let answer = client::xml(self.client.send(&request).await?).await?;
        let encoded = answer.text_of("EncodingType") == "url";
        let decode = |text: &str| if encoded { client::decode(text) } else { text.to_owned() };
        let object = |node: &Node| Object {
            key: decode(node.text_of("Key")),
            size: node.text_of("Size").parse().unwrap_or(0),
            modified: sign::parse_time(node.text_of("LastModified")),
            class: node.text_of("StorageClass").to_owned(),
        };
        let more = answer.text_of("IsTruncated") == "true";
        Ok(Page {
            objects: answer.all("Contents").map(object).collect(),
            folders: answer.all("CommonPrefixes").map(|node| decode(node.text_of("Prefix"))).collect(),
            next: Some(answer.text_of("NextContinuationToken").to_owned()).filter(|token| more && !token.is_empty()),
        })
    }

    pub async fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let (bucket, key) = split(path);
        if bucket.is_empty() {
            // The key may be limited to its bucket.
            return if self.bucket.is_empty() {
                self.buckets().await
            } else {
                Ok(vec![entry(&self.bucket, EntryKind::Dir, 0, None)])
            };
        }
        let prefix = prefix(key);
        let mut entries = Vec::new();
        let mut next = None;
        loop {
            let page = self.page(bucket, &prefix, true, next.as_deref(), 1000).await?;
            let name = |key: &str| key.strip_prefix(&prefix).unwrap_or_default().to_owned();
            let folders = page.folders.iter().map(|f| entry(name(f).trim_end_matches('/'), EntryKind::Dir, 0, None));
            entries.extend(folders);
            entries.extend(page.objects.iter().map(|o| entry(&name(&o.key), EntryKind::File, o.size, o.modified)));
            next = page.next;
            if next.is_none() {
                entries.retain(|e: &Entry| is_name(&e.name));
                return Ok(entries);
            }
        }
    }

    /// Everything whose key starts with `prefix`, in the order of the keys.
    async fn all(&self, bucket: &str, prefix: &str) -> Result<Vec<Object>> {
        let mut objects = Vec::new();
        let mut next = None;
        loop {
            let page = self.page(bucket, prefix, false, next.as_deref(), 1000).await?;
            objects.extend(page.objects);
            next = page.next;
            if next.is_none() {
                return Ok(objects);
            }
        }
    }

    async fn object(&self, bucket: &str, key: &str) -> Result<Option<Object>> {
        // Keys are listed in order, so this one is the first of those that start with it.
        let page = self.page(bucket, key, false, None, 1).await?;
        Ok(page.objects.into_iter().find(|object| object.key == key))
    }

    /// A file and a folder may have the same name; then this is the file.
    pub async fn stat(&self, path: &str) -> Result<Entry> {
        let (bucket, key) = split(path);
        let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
        if key.is_empty() {
            if !bucket.is_empty() {
                self.page(bucket, "", true, None, 1).await?;
            }
            return Ok(entry(name, EntryKind::Dir, 0, None));
        }
        if let Some(object) = self.object(bucket, key).await? {
            return Ok(entry(name, EntryKind::File, object.size, object.modified));
        }
        if self.page(bucket, &prefix(key), false, None, 1).await?.objects.is_empty() {
            return Err(Error::NotFound(path.into()));
        }
        Ok(entry(name, EntryKind::Dir, 0, None))
    }

    async fn exists(&self, path: &str) -> Result<bool> {
        match self.stat(path).await {
            Ok(_) => Ok(true),
            Err(Error::NotFound(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn check_free(&self, path: &str) -> Result<()> {
        if self.exists(path).await? { Err(Error::AlreadyExists(path.into())) } else { Ok(()) }
    }

    pub async fn create_dir(&self, path: &str) -> Result<()> {
        let (bucket, key) = file(path)?;
        self.check_free(path).await?;
        let key = prefix(key);
        self.client.send(&Request::new(Method::PUT, bucket, &key)).await.map(drop)
    }

    pub async fn create_file(&self, path: &str) -> Result<()> {
        let (bucket, key) = file(path)?;
        self.check_free(path).await?;
        let request = Request::new(Method::PUT, bucket, key).header("content-type", content_type(key));
        self.client.send(&self.only_new(request)).await.map(drop)
    }

    /// Lets the service refuse the request if someone else made the file in the meantime. Other
    /// services than Amazon's may not know this.
    fn only_new<'a>(&self, request: Request<'a>) -> Request<'a> {
        if self.client.amazon { request.header("if-none-match", "*") } else { request }
    }

    /// Moves a file, replacing the one at `to` if `overwrite` is set.
    pub async fn rename(&self, from: &str, to: &str, overwrite: bool) -> Result<()> {
        let ((bucket, key), (to_bucket, to_key)) = (file(from)?, file(to)?);
        if (bucket, key) == (to_bucket, to_key) {
            return Ok(());
        }
        let Some(object) = self.object(bucket, key).await? else {
            self.stat(from).await?;
            return Err(Error::Unsupported("folders on S3 cannot be renamed or moved yet"));
        };
        match self.stat(to).await {
            Err(Error::NotFound(_)) => {}
            Ok(old) if overwrite && old.kind == EntryKind::File => {}
            Ok(_) => return Err(Error::AlreadyExists(to.into())),
            Err(error) => return Err(error),
        }
        if object.size > MAX_COPY {
            return Err(Error::Unsupported("files over 5 GB on S3 cannot be renamed or moved yet"));
        }
        let mut request = Request::new(Method::PUT, to_bucket, to_key)
            .header("x-amz-copy-source", format!("/{bucket}/{}", client::encode(key, true)));
        // Otherwise the copy would go to the standard class, which has another price.
        if !matches!(object.class.as_str(), "" | "STANDARD") {
            request = request.header("x-amz-storage-class", object.class);
        }
        // A copy can fail after the service has answered that it is fine.
        client::xml(self.client.send(&request).await?).await?;
        self.remove_key(bucket, key).await
    }

    async fn remove_key(&self, bucket: &str, key: &str) -> Result<()> {
        self.client.send(&Request::new(Method::DELETE, bucket, key)).await.map(drop)
    }

    /// The file at `path`, or everything in the folder there.
    async fn keys(&self, path: String) -> Result<Vec<(String, String)>> {
        let (bucket, key) = file(&path)?;
        let folder = prefix(key);
        let (object, inside) = tokio::try_join!(self.object(bucket, key), self.page(bucket, &folder, false, None, 1))?;
        match (object, inside.objects.is_empty()) {
            (Some(object), true) => Ok(vec![(bucket.into(), object.key)]),
            // The path does not say which of the two is meant.
            (Some(_), false) => Err(Error::Unsupported("there is a file and a folder with this name, so neither was deleted")),
            (None, false) => Ok(self.all(bucket, &folder).await?.into_iter().map(|o| (bucket.into(), o.key)).collect()),
            (None, true) => Err(Error::NotFound(path)),
        }
    }

    /// Deletes files, and folders with everything in them. As in [`crate::Sftp::remove`].
    pub async fn remove(&self, paths: &[String], mut progress: impl FnMut(u64, u64)) -> Result<()> {
        let mut lists = std::pin::pin!(stream::iter(paths.to_vec()).map(|path| self.keys(path)).buffered(REMOVE_AT_ONCE));
        let mut found = Vec::new();
        while let Some(keys) = lists.next().await {
            found.extend(keys?);
        }
        let (mut done, total) = (0, found.len() as u64);
        progress(done, total);
        let remove = |(bucket, key): (String, String)| async move { self.remove_key(&bucket, &key).await };
        let mut replies = std::pin::pin!(stream::iter(found).map(remove).buffer_unordered(REMOVE_AT_ONCE));
        while let Some(reply) = replies.next().await {
            reply?;
            done += 1;
            progress(done, total);
        }
        Ok(())
    }

    /// Everything under `root`, parent folders first.
    pub async fn walk(&self, root: &str) -> Result<Vec<WalkItem>> {
        let (bucket, key) = split(root);
        let mut found = Vec::new();
        if bucket.is_empty() {
            for bucket in self.list("/").await? {
                let remote = join_remote("/", &bucket.name);
                let inside = Box::pin(self.walk(&remote)).await?;
                let name = bucket.name.clone();
                found.push(WalkItem { remote, relative: vec![name.clone()], entry: bucket });
                found.extend(inside.into_iter().map(|mut item| {
                    item.relative.insert(0, name.clone());
                    item
                }));
            }
            return Ok(found);
        }
        let prefix = prefix(key);
        let root = root.trim_end_matches('/');
        let mut folders = std::collections::HashSet::new();
        for object in self.all(bucket, &prefix).await? {
            let inside = object.key.strip_prefix(&prefix).unwrap_or_default();
            let parts: Vec<&str> = inside.trim_end_matches('/').split('/').collect();
            // Keys that cannot be paths, such as "a//b" or "../b".
            if !parts.iter().all(|part| is_name(part)) {
                continue;
            }
            let depth = if inside.ends_with('/') { parts.len() } else { parts.len() - 1 };
            let mut add = |parts: &[&str], entry| {
                let relative = parts.iter().map(|part| part.to_string()).collect();
                found.push(WalkItem { remote: format!("{root}/{}", parts.join("/")), relative, entry });
            };
            for end in 1..=depth {
                if folders.insert(parts[..end].join("/")) {
                    add(&parts[..end], entry(parts[end - 1], EntryKind::Dir, 0, None));
                }
            }
            if depth < parts.len() {
                add(&parts, entry(parts[depth], EntryKind::File, object.size, object.modified));
            }
        }
        Ok(found)
    }

    pub(crate) async fn open_read(&self, path: &str) -> Result<S3File> {
        let (bucket, key) = file(path)?;
        let mut file = S3File {
            s3: self.clone(),
            bucket: bucket.into(),
            key: key.into(),
            size: 0,
            tag: None,
            at: 0,
            body: None,
            ready: Bytes::new(),
        };
        file.open().await?;
        Ok(file)
    }

    /// Replaces the content of a file, or creates it. What the owner has set for it, such as its
    /// type and how long browsers may keep it, stays.
    pub async fn write(&self, path: &str, content: &[u8]) -> Result<()> {
        const KEPT: [&str; 8] = [
            "content-type", "cache-control", "content-disposition", "content-encoding", "content-language", "expires",
            "x-amz-storage-class", "x-amz-website-redirect-location",
        ];
        let (bucket, key) = file(path)?;
        let mut request = Request::new(Method::PUT, bucket, key).body(Bytes::copy_from_slice(content));
        match self.client.send(&Request::new(Method::HEAD, bucket, key)).await {
            Ok(old) => {
                for (name, value) in old.headers() {
                    let name = name.as_str();
                    if let Ok(value) = value.to_str()
                        && (KEPT.contains(&name) || name.starts_with("x-amz-meta-"))
                    {
                        request = request.header(name, value);
                    }
                }
            }
            Err(Error::NotFound(_)) => request = request.header("content-type", content_type(key)),
            Err(error) => return Err(error),
        }
        self.client.send(&request).await.map(drop)
    }

    /// Sends a file. A file only appears, or changes, when all of it has arrived.
    pub(crate) async fn upload(
        &self,
        local: &Path,
        remote: &str,
        overwrite: bool,
        mut on_step: impl FnMut(UploadStep),
    ) -> Result<u64> {
        let (bucket, key) = file(remote)?;
        let mut source = tokio::fs::File::open(local).await?;
        let size = source.metadata().await?.len();
        if !overwrite && !self.client.amazon {
            self.check_free(remote).await?;
        }
        let part = PART.max(size.div_ceil(MAX_PARTS));
        let sent = Arc::new(AtomicU64::new(0));
        let guarded = |request| if overwrite { request } else { self.only_new(request) };
        let first = read_part(&mut source, part).await?;

        if (first.len() as u64) < part {
            on_step(UploadStep::Started(None));
            let total = first.len() as u64;
            let request = Request::new(Method::PUT, bucket, key)
                .header("content-type", content_type(key))
                .body(first)
                .count(sent.clone());
            let request = guarded(request);
            let mut work = std::pin::pin!(self.client.send(&request));
            let mut finishing = false;
            loop {
                tokio::select! {
                    answer = &mut work => {
                        answer.map_err(|error| taken(error, remote))?;
                        on_step(UploadStep::Sent(total));
                        return Ok(total);
                    }
                    _ = tokio::time::sleep(REPORT_EVERY) => {
                        let now = sent.load(Ordering::Relaxed).min(total);
                        on_step(UploadStep::Sent(now));
                        if now == total && !finishing {
                            finishing = true;
                            on_step(UploadStep::Finishing);
                        }
                    }
                }
            }
        }

        let start = Request::new(Method::POST, bucket, key).query("uploads", "").header("content-type", content_type(key));
        let id = client::xml(self.client.send(&start).await?).await?.text_of("UploadId").to_owned();
        on_step(UploadStep::Started(Some(format!("{remote}\n{id}"))));
        let result = async {
            let mut tags = Vec::new();
            let mut running = FuturesUnordered::new();
            let mut total = 0;
            let mut next = Some(first);
            loop {
                while running.len() < PARTS_AT_ONCE
                    && let Some(bytes) = next.take()
                {
                    total += bytes.len() as u64;
                    let last = (bytes.len() as u64) < part;
                    tags.push(String::new());
                    let number = tags.len();
                    let request = Request::new(Method::PUT, bucket, key)
                        .query("partNumber", number.to_string())
                        .query("uploadId", &id)
                        .body(bytes)
                        .count(sent.clone());
                    running.push(async move { (number, self.client.send(&request).await) });
                    if !last {
                        next = Some(read_part(&mut source, part).await?).filter(|bytes| !bytes.is_empty());
                    }
                }
                tokio::select! {
                    answer = running.next() => {
                        let Some((number, answer)) = answer else { break };
                        let tag = answer?.headers().get("etag").and_then(|tag| tag.to_str().ok()).map(str::to_owned);
                        tags[number - 1] = tag.ok_or_else(|| Error::S3("the answer has no ETag".into()))?;
                    }
                    _ = tokio::time::sleep(REPORT_EVERY) => {}
                }
                on_step(UploadStep::Sent(sent.load(Ordering::Relaxed).min(total)));
            }
            on_step(UploadStep::Sent(total));
            on_step(UploadStep::Finishing);
            let parts: String = tags
                .iter()
                .enumerate()
                .map(|(i, tag)| format!("<Part><PartNumber>{}</PartNumber><ETag>{}</ETag></Part>", i + 1, xml::escape(tag)))
                .collect();
            let body = format!("<CompleteMultipartUpload>{parts}</CompleteMultipartUpload>");
            let finish = Request::new(Method::POST, bucket, key).query("uploadId", &id).body(body.into());
            let answer = self.client.send(&guarded(finish)).await.map_err(|error| taken(error, remote))?;
            client::xml(answer).await?;
            Ok(total)
        }
        .await;
        if result.is_err() {
            let _ = self.abort(bucket, key, &id).await;
        }
        result
    }

    /// Deletes the pieces of an upload that was stopped. They cannot be seen, but they cost money.
    /// `part`: what [`UploadStep::Started`] named.
    pub(crate) async fn remove_part(&self, part: &str) -> Result<()> {
        let (path, id) = part.split_once('\n').ok_or_else(|| Error::NotFound(part.into()))?;
        let (bucket, key) = file(path)?;
        self.abort(bucket, key, id).await
    }

    async fn abort(&self, bucket: &str, key: &str, id: &str) -> Result<()> {
        self.client.send(&Request::new(Method::DELETE, bucket, key).query("uploadId", id)).await.map(drop)
    }
}

/// Adds the path to the answer that the file exists.
fn taken(error: Error, remote: &str) -> Error {
    if let Error::AlreadyExists(_) = error { Error::AlreadyExists(remote.into()) } else { error }
}

async fn read_part(source: &mut tokio::fs::File, part: u64) -> Result<Bytes> {
    let mut content = Vec::new();
    source.take(part).read_to_end(&mut content).await?;
    Ok(content.into())
}

/// A file that is being read. If the connection breaks, it goes on where it was.
pub(crate) struct S3File {
    s3: S3,
    bucket: String,
    key: String,
    size: u64,
    /// The version that is being read.
    tag: Option<String>,
    /// Where `body` goes on.
    at: u64,
    body: Option<reqwest::Response>,
    ready: Bytes,
}

impl S3File {
    async fn open(&mut self) -> Result<()> {
        let mut request = Request::new(Method::GET, &self.bucket, &self.key);
        if self.at > 0 {
            request = request.header("range", format!("bytes={}-", self.at));
        }
        if let Some(tag) = &self.tag {
            request = request.header("if-match", tag);
        }
        let again = self.tag.is_some();
        let body = self.s3.client.send(&request).await.map_err(|error| match error {
            Error::AlreadyExists(_) if again => Error::S3("the file changed while it was being read".into()),
            error => error,
        })?;
        // Without the range, the wrong part of the file would be read.
        if self.at > 0 && body.status() != reqwest::StatusCode::PARTIAL_CONTENT {
            return Err(Error::S3("the service cannot read from the middle of a file".into()));
        }
        let header = |name: &str| body.headers().get(name).and_then(|value| value.to_str().ok());
        if self.tag.is_none() {
            self.tag = header("etag").map(str::to_owned);
            self.size = header("content-length").and_then(|size| size.parse().ok()).unwrap_or(u64::MAX);
        }
        self.body = Some(body);
        Ok(())
    }

    pub(crate) async fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        let mut filled = 0;
        let mut failures = 0;
        while filled < buffer.len() {
            if !self.ready.is_empty() {
                let count = self.ready.len().min(buffer.len() - filled);
                buffer[filled..filled + count].copy_from_slice(&self.ready.split_to(count));
                filled += count;
                continue;
            }
            if self.at >= self.size {
                break;
            }
            let Some(body) = &mut self.body else {
                self.open().await?;
                continue;
            };
            let error = match tokio::time::timeout(READ_TIMEOUT, body.chunk()).await {
                Ok(Ok(Some(bytes))) => {
                    self.at += bytes.len() as u64;
                    self.ready = bytes;
                    failures = 0;
                    continue;
                }
                Ok(Ok(None)) if self.size == u64::MAX => break,
                Ok(Ok(None)) => Error::S3("the connection was closed too early".into()),
                Ok(Err(error)) => client::network(&error),
                Err(_) => Error::Timeout(READ_TIMEOUT.as_secs()),
            };
            failures += 1;
            if failures > READ_RETRIES {
                return Err(error);
            }
            self.body = None;
            tokio::time::sleep(client::pause(failures)).await;
        }
        Ok(filled)
    }

    pub(crate) fn seek(&mut self, position: u64) {
        self.at = position;
        self.body = None;
        self.ready = Bytes::new();
    }
}

/// Browsers go by this type when they open a file straight from a bucket.
fn content_type(key: &str) -> &'static str {
    let name = key.rsplit('/').next().unwrap_or(key);
    match name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).as_deref().unwrap_or_default() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "xml" => "application/xml",
        "txt" | "log" | "md" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "zip" => "application/zip",
        "gz" | "tgz" => "application/gzip",
        "tar" => "application/x-tar",
        _ => "application/octet-stream",
    }
}
