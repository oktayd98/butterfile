//! Runs against the small S3 service of `butterfile-test-server`.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

use butterfile_core::{EntryKind, Error, OnConflict, S3, S3Options, Secret, Storage, Transfer, TransferState, Transfers};
use butterfile_test_server::{BUCKET, S3Server};

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("butterfile-s3-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn options(server: &S3Server, bucket: &str) -> S3Options {
    S3Options {
        endpoint: format!("http://{}", server.address),
        region: String::new(),
        bucket: bucket.into(),
        key_id: server.key_id.clone(),
        secret: Secret::new(&server.secret),
    }
}

async fn start() -> (S3Server, Storage) {
    let server = S3Server::start(0).await.unwrap();
    let s3 = S3::connect(options(&server, BUCKET)).await.unwrap();
    (server, s3.into())
}

fn at(path: &str) -> String {
    format!("/{BUCKET}/{path}")
}

fn bytes(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i * 31 + i / 977) as u8).collect()
}

async fn names(storage: &Storage, path: &str) -> Vec<(String, EntryKind)> {
    let mut found: Vec<_> = storage.list(path).await.unwrap().into_iter().map(|e| (e.name, e.kind)).collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

#[tokio::test]
async fn connects_and_explains_why_not() {
    let server = S3Server::start(0).await.unwrap();
    let s3 = S3::connect(options(&server, "")).await.unwrap();
    assert_eq!(s3.home(), "/");
    assert_eq!(s3.list("/").await.unwrap()[0].name, BUCKET);
    assert_eq!(s3.list("/").await.unwrap()[0].modified, Some(1_735_787_045));

    server.state.lock().unwrap().no_bucket_list = true;
    let error = S3::connect(options(&server, "")).await.err().unwrap();
    assert!(error.to_string().contains("enter a bucket"), "{error}");
    let s3 = S3::connect(options(&server, BUCKET)).await.unwrap();
    assert_eq!(s3.home(), format!("/{BUCKET}"));
    assert_eq!(s3.list("/").await.unwrap()[0].name, BUCKET);

    let error = S3::connect(options(&server, "other")).await.err().unwrap();
    assert!(matches!(&error, Error::NotFound(path) if path == "/other"), "{error}");
    let wrong = S3Options { secret: Secret::new("x"), ..options(&server, BUCKET) };
    assert_eq!(S3::connect(wrong).await.err().unwrap().to_string(), "the access key was refused: the secret key is wrong");
    let wrong = S3Options { key_id: "x".into(), ..options(&server, BUCKET) };
    assert!(matches!(S3::connect(wrong).await.err().unwrap(), Error::AccessKey(_)));
    let wrong = S3Options { endpoint: "no-such-host.invalid".into(), ..options(&server, BUCKET) };
    assert_eq!(S3::connect(wrong).await.err().unwrap().to_string(), "the server address was not found");
}

#[tokio::test]
async fn lists_folders() {
    let (server, s3) = start().await;
    for i in 0..250 {
        server.put(&format!("many/{i:03}.txt"), "x");
    }
    for key in ["a b+c/ç%.txt", "a b+c/deep/er/x", "empty/", "top.txt", "odd//x", "../up", "same", "same/x"] {
        server.put(key, "content");
    }
    use EntryKind::{Dir, File};
    let expected = [("a b+c", Dir), ("empty", Dir), ("many", Dir), ("odd", Dir), ("same", Dir), ("same", File), ("top.txt", File)];
    let mut found = names(&s3, &at("")).await;
    found.sort_by_key(|(name, kind)| (name.clone(), *kind == File));
    assert_eq!(found, expected.map(|(name, kind)| (name.to_owned(), kind)));
    assert_eq!(names(&s3, &at("many")).await.len(), 250);
    assert_eq!(names(&s3, &at("a b+c")).await, [("deep".into(), Dir), ("ç%.txt".into(), File)]);
    assert!(names(&s3, &at("empty")).await.is_empty());

    let walked: Vec<_> = s3.walk(&at("a b+c")).await.unwrap().into_iter().map(|i| (i.remote, i.relative.join("/"), i.entry.kind)).collect();
    let item = |path: &str, kind| (at(&format!("a b+c/{path}")), path.to_owned(), kind);
    assert_eq!(walked, [item("deep", Dir), item("deep/er", Dir), item("deep/er/x", File), item("ç%.txt", File)]);

    let file = s3.stat(&at("top.txt")).await.unwrap();
    assert_eq!((file.kind, file.size), (File, 7));
    let age = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 - i64::from(file.modified.unwrap());
    assert!((0..60).contains(&age), "{age}");
    assert_eq!(s3.stat(&at("many")).await.unwrap().kind, Dir);
    assert!(matches!(s3.stat(&at("man")).await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn changes_files() {
    let (server, s3) = start().await;
    s3.create_dir(&at("Yeni klasör")).await.unwrap();
    s3.create_file(&at("Yeni klasör/a.html")).await.unwrap();
    assert_eq!(server.keys(), ["Yeni klasör/", "Yeni klasör/a.html"]);
    for taken in ["Yeni klasör", "Yeni klasör/a.html"] {
        assert!(matches!(s3.create_dir(&at(taken)).await, Err(Error::AlreadyExists(_))));
        assert!(matches!(s3.create_file(&at(taken)).await, Err(Error::AlreadyExists(_))));
    }
    assert!(s3.create_dir("/another-bucket").await.is_err());

    let headers = |key: &str| server.state.lock().unwrap().objects[key].headers.clone();
    assert_eq!(headers("Yeni klasör/a.html")["content-type"], "text/html; charset=utf-8");
    server.state.lock().unwrap().objects.get_mut("Yeni klasör/a.html").unwrap().headers =
        [("content-type", "text/x"), ("cache-control", "max-age=1"), ("x-amz-meta-by", "me")].map(|(a, b)| (a.into(), b.into())).into();
    let before = headers("Yeni klasör/a.html");
    s3.write(&at("Yeni klasör/a.html"), "içerik".as_bytes()).await.unwrap();
    assert_eq!(headers("Yeni klasör/a.html"), before);
    assert_eq!(s3.read(&at("Yeni klasör/a.html"), 100).await.unwrap(), "içerik".as_bytes());

    s3.rename(&at("Yeni klasör/a.html"), &at("b+ç.html")).await.unwrap();
    assert_eq!(headers("b+ç.html"), before);
    assert_eq!(server.keys(), ["Yeni klasör/", "b+ç.html"]);
    server.put("c", "old");
    assert!(matches!(s3.rename(&at("b+ç.html"), &at("c")).await, Err(Error::AlreadyExists(_))));
    assert!(matches!(s3.replace(&at("b+ç.html"), &at("Yeni klasör")).await, Err(Error::AlreadyExists(_))));
    s3.replace(&at("b+ç.html"), &at("c")).await.unwrap();
    s3.replace(&at("c"), &at("c")).await.unwrap();
    assert_eq!(s3.read(&at("c"), 100).await.unwrap(), "içerik".as_bytes());
    assert!(matches!(s3.rename(&at("Yeni klasör"), &at("x")).await, Err(Error::Unsupported(_))));
    assert!(matches!(s3.rename(&at("none"), &at("x")).await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn deletes_only_what_was_chosen() {
    let (server, s3) = start().await;
    for i in 0..150 {
        server.put(&format!("dir/{i}"), "x");
    }
    for key in ["dir/", "dir/odd//x", "dir2/x", "dir.txt", "one", "one2", "both", "both/x"] {
        server.put(key, "x");
    }
    let mut seen = Vec::new();
    s3.remove(&[at("dir"), at("one")], |done, total| seen.push((done, total))).await.unwrap();
    assert_eq!(server.keys(), ["both", "both/x", "dir.txt", "dir2/x", "one2"]);
    assert_eq!((seen[0], *seen.last().unwrap()), ((0, 153), (153, 153)));
    assert!(matches!(s3.remove(&[at("one2"), at("none")], |_, _| {}).await, Err(Error::NotFound(_))));
    assert!(matches!(s3.remove(&[at("both")], |_, _| {}).await, Err(Error::Unsupported(_))));
    assert!(s3.remove(&[format!("/{BUCKET}")], |_, _| {}).await.is_err());
    assert_eq!(server.keys().len(), 5);
}

#[tokio::test]
async fn reads_through_failures() {
    let (server, s3) = start().await;
    let content = bytes(5_000_000);
    server.put("big", content.clone());
    server.state.lock().unwrap().cuts = 3;
    server.state.lock().unwrap().failures = 2;
    assert!(s3.read(&at("big"), 10 << 20).await.unwrap() == content);
    let left = |state: &butterfile_test_server::S3State| (state.cuts, state.failures);
    assert_eq!(left(&server.state.lock().unwrap()), (0, 0));
    assert!(matches!(s3.read(&at("big"), 1 << 20).await, Err(Error::TooLarge(1))));

    let mut file = s3.open_read(&at("big")).await.unwrap();
    let mut buffer = [0; 1000];
    file.seek(4_999_500).await.unwrap();
    assert_eq!(file.read(&mut buffer).await.unwrap(), 500);
    assert!(buffer[..500] == content[4_999_500..]);
    assert_eq!(file.read(&mut buffer).await.unwrap(), 0);
    // The rest of a file that has changed does not fit the start.
    file.seek(10).await.unwrap();
    server.put("big", "another file altogether");
    assert!(file.read(&mut buffer).await.err().unwrap().to_string().contains("changed"));
    server.put("empty", "");
    assert!(s3.read(&at("empty"), 10).await.unwrap().is_empty());
}

struct Watched {
    transfers: Transfers,
    seen: Arc<Mutex<Vec<Transfer>>>,
}

fn watched() -> Watched {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    Watched { transfers: Transfers::new(move |t| log.lock().unwrap().push(t.clone())), seen }
}

impl Watched {
    async fn until(&self, id: u64, state: TransferState) -> Transfer {
        for _ in 0..3000 {
            if let Some(last) = self.seen.lock().unwrap().iter().rfind(|t| t.id == id)
                && last.state == state
            {
                return last.clone();
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{state:?} was not reached: {:?}", self.seen.lock().unwrap().last());
    }
}

#[tokio::test]
async fn transfers_folders_both_ways() {
    let (server, s3) = start().await;
    let temp = Temp::new("both-ways");
    let tree = temp.0.join("tree");
    std::fs::create_dir_all(tree.join("sub/boş")).unwrap();
    // Exactly two pieces, a bit more than two, and none.
    for (name, size) in [("two.bin", 16 << 20), ("more.bin", (16 << 20) + 5), ("sub/small ü.css", 300_000), ("sub/empty", 0)] {
        std::fs::write(tree.join(name), bytes(size)).unwrap();
    }
    server.state.lock().unwrap().failures = 0;
    let watched = watched();
    let id = watched.transfers.upload(s3.clone(), "s", vec![tree.clone()], &at("in"));
    tokio::time::sleep(Duration::from_millis(30)).await;
    server.state.lock().unwrap().failures = 3;
    let done = watched.until(id, TransferState::Done).await;
    assert_eq!((done.files_done, done.done), (4, (32 << 20) + 300_005));
    assert_eq!(
        server.keys(),
        ["in/tree/", "in/tree/more.bin", "in/tree/sub/", "in/tree/sub/boş/", "in/tree/sub/empty", "in/tree/sub/small ü.css", "in/tree/two.bin"]
    );
    {
        let state = server.state.lock().unwrap();
        assert!(state.uploads.is_empty());
        assert!(*state.objects["in/tree/more.bin"].content == bytes((16 << 20) + 5));
        assert!(*state.objects["in/tree/two.bin"].content == bytes(16 << 20));
        assert_eq!(state.objects["in/tree/sub/small ü.css"].headers["content-type"], "text/css; charset=utf-8");
    }

    let back = temp.0.join("back");
    std::fs::create_dir(&back).unwrap();
    server.state.lock().unwrap().cuts = 2;
    let id = watched.transfers.download(s3.clone(), "s", vec![at("in/tree")], back.clone());
    watched.until(id, TransferState::Done).await;
    for name in ["two.bin", "more.bin", "sub/small ü.css", "sub/empty"] {
        assert!(std::fs::read(back.join("tree").join(name)).unwrap() == std::fs::read(tree.join(name)).unwrap(), "{name}");
    }
    assert!(back.join("tree/sub/boş").is_dir());

    // Existing files are not touched until the user decides.
    std::fs::write(tree.join("two.bin"), "new").unwrap();
    let id = watched.transfers.upload(s3.clone(), "s", vec![tree.join("two.bin")], &at("in/tree"));
    let conflict = watched.until(id, TransferState::Conflict).await;
    assert_eq!(conflict.conflicts[0].old_size, 16 << 20);
    watched.transfers.retry(id, s3.clone(), Some(OnConflict::Overwrite));
    watched.until(id, TransferState::Done).await;
    assert_eq!(s3.read(&at("in/tree/two.bin"), 100).await.unwrap(), b"new");
}

#[tokio::test]
async fn a_stopped_upload_leaves_nothing() {
    let (server, s3) = start().await;
    let temp = Temp::new("stopped");
    let big = temp.0.join("big.bin");
    std::fs::write(&big, bytes(300 << 20)).unwrap();
    let watched = watched();
    let id = watched.transfers.upload(s3, "s", vec![big], &at("in"));
    while server.state.lock().unwrap().uploads.values().all(|(_, parts)| parts.is_empty()) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    watched.transfers.cancel(id);
    watched.until(id, TransferState::Cancelled).await;
    assert!(server.keys().is_empty());
    assert!(server.state.lock().unwrap().uploads.is_empty());
    let sent: Vec<u64> = watched.seen.lock().unwrap().iter().map(|t| t.done).collect();
    assert!(sent.is_sorted(), "{sent:?}");
}

/// Needs the internet: cargo test -p butterfile-core --test s3 -- --ignored
#[tokio::test]
#[ignore]
async fn amazon_answers() {
    for (bucket, region) in [("", ""), ("", "eu-central-1"), ("noaa-ghcn-pds", "eu-west-1"), ("butterfile.no.such", "")] {
        let options = S3Options {
            endpoint: String::new(),
            region: region.into(),
            bucket: bucket.into(),
            key_id: "AKIAIOSFODNN7EXAMPLE".into(),
            secret: Secret::new("not-a-secret"),
        };
        let error = S3::connect(options).await.err().unwrap();
        println!("{bucket:?} {region:?}: {error}");
        assert!(matches!(error, Error::AccessKey(_) | Error::NotFound(_)), "{error:?}");
    }
}
