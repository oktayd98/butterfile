use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU32, AtomicUsize, Ordering},
    },
    time::Duration,
};

use butterfile_core::{
    Auth, ConnectOptions, Connection, EntryKind, Error, MemoryHostKeys, Secret, Sftp, Storage, child_path, typed_path,
};
use butterfile_test_server::{Files, Options, TestServer, USER, generated, random_host_key};

fn options(server: &TestServer) -> ConnectOptions {
    ConnectOptions {
        host: server.address.ip().to_string(),
        port: server.address.port(),
        user: USER.into(),
        auth: Auth::Password(Secret::new(server.password.clone())),
    }
}

async fn connect(server: &TestServer) -> (Connection, Sftp) {
    let fingerprint = server.fingerprint.clone();
    let policy = MemoryHostKeys::new(move |key| key.fingerprint == fingerprint);
    let connection = Connection::connect(options(server), Arc::new(policy)).await.unwrap();
    let sftp = connection.open_sftp().await.unwrap();
    (connection, sftp)
}

/// Temporary folder, deleted when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("butterfile-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn lists_folder_with_metadata() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;

    let entries = sftp.list("/site").await.unwrap();
    let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        ["assets", "backup-200mb.bin", "backup-5mb.bin", "index.html", "çalışma günlüğü.txt"]
    );
    assert_eq!(entries[0].kind, EntryKind::Dir);
    let backup = &entries[2];
    assert_eq!((backup.kind, backup.size, backup.mode), (EntryKind::File, 5 << 20, 0o644));
    // Owner names come only from the `longname` field.
    assert_eq!((&*backup.owner, &*backup.group), ("deploy", "www-data"));
    assert!(backup.modified.is_some());
}

#[tokio::test]
async fn lists_fifty_thousand_files_completely_and_in_order() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;

    let entries = sftp.list("/big-50000").await.unwrap();
    assert_eq!(entries.len(), 50_000);
    assert!(entries.is_sorted_by(|a, b| a.name < b.name));
    // Replies left over from the pipeline must not break the next listing.
    assert_eq!(sftp.list("/big-10000").await.unwrap().len(), 10_000);
}

#[tokio::test]
async fn missing_and_empty_folders() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;
    assert!(sftp.list("/incoming").await.unwrap().is_empty());
    assert!(matches!(sftp.list("/missing").await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn uploads_and_downloads_without_corruption() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;
    let temp = TempDir::new();

    // A size that does not line up with packet or buffer boundaries.
    let content = generated(42, 0, 3 * 1024 * 1024 + 77);
    let local = temp.0.join("upload ü.bin");
    std::fs::write(&local, &content).unwrap();

    let mut last = 0;
    let sent = sftp.upload(&local, "/incoming/upload ü.bin", false, |n| last = n).await.unwrap();
    assert_eq!((sent, last), (content.len() as u64, content.len() as u64));
    assert!(server.files.read_all("/incoming/upload ü.bin").unwrap() == content);

    let back = temp.0.join("download.bin");
    Storage::from(sftp.clone()).download("/incoming/upload ü.bin", &back, false, |_| {}).await.unwrap();
    assert!(std::fs::read(&back).unwrap() == content);

    let empty = temp.0.join("empty ş.txt");
    std::fs::write(&empty, "").unwrap();
    assert_eq!(sftp.upload(&empty, "/incoming/empty ş.txt", false, |_| {}).await.unwrap(), 0);
}

#[tokio::test]
async fn never_overwrites_without_permission() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;
    let temp = TempDir::new();
    let local = temp.0.join("index.html");
    std::fs::write(&local, "local").unwrap();
    let original = server.files.read_all("/site/index.html").unwrap();

    let upload = sftp.upload(&local, "/site/index.html", false, |_| {}).await;
    assert!(matches!(upload, Err(Error::AlreadyExists(_))));
    assert_eq!(server.files.read_all("/site/index.html").unwrap(), original);

    let download = Storage::from(sftp.clone()).download("/site/index.html", &local, false, |_| {}).await;
    assert!(matches!(download, Err(Error::AlreadyExists(_))));
    assert_eq!(std::fs::read(&local).unwrap(), b"local");

    let rename = sftp.rename("/site/backup-5mb.bin", "/site/index.html").await;
    assert!(matches!(rename, Err(Error::AlreadyExists(_))));

    sftp.upload(&local, "/site/index.html", true, |_| {}).await.unwrap();
    assert_eq!(server.files.read_all("/site/index.html").unwrap(), b"local");
}

#[tokio::test]
async fn failed_download_leaves_nothing_behind() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;
    let temp = TempDir::new();
    let result = Storage::from(sftp.clone()).download("/site/missing.bin", &temp.0.join("missing.bin"), false, |_| {}).await;
    assert!(matches!(result, Err(Error::NotFound(_))));
    assert_eq!(std::fs::read_dir(&temp.0).unwrap().count(), 0);
}

#[tokio::test]
async fn moves_folder_inside_server() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;
    sftp.rename("/site/assets", "/incoming/assets").await.unwrap();
    assert!(!sftp.exists("/site/assets").await.unwrap());
    assert_eq!(sftp.list("/incoming/assets/icons").await.unwrap()[0].name, "logo.png");
}

#[tokio::test]
async fn walks_nested_folders_parents_first() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;
    let found = sftp.walk("/site/assets").await.unwrap();
    let paths: Vec<_> = found.iter().map(|item| item.relative.join("/")).collect();
    assert_eq!(paths, ["icons", "site.css", "icons/logo.png"]);
}

#[tokio::test]
async fn remote_file_seeks_and_stops_at_end() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;
    let mut file = sftp.open_read("/site/backup-5mb.bin").await.unwrap();
    let mut buffer = vec![0; 300_000];

    file.seek(1_000_003).await.unwrap();
    assert_eq!(file.read(&mut buffer).await.unwrap(), buffer.len());
    assert!(buffer == generated(5, 1_000_003, buffer.len()));

    file.seek((5 << 20) - 10).await.unwrap();
    assert_eq!(file.read(&mut buffer).await.unwrap(), 10);
    assert_eq!(file.read(&mut buffer).await.unwrap(), 0);
}

#[tokio::test]
async fn wrong_password_is_rejected() {
    let server = TestServer::start(Files::default()).await.unwrap();
    let mut wrong = options(&server);
    wrong.auth = Auth::Password(Secret::new("wrong"));
    let result = Connection::connect(wrong, Arc::new(MemoryHostKeys::new(|_| true))).await;
    assert!(matches!(result, Err(Error::AuthRejected(_))));
}

#[tokio::test]
async fn new_host_key_needs_approval_and_is_remembered() {
    let server = TestServer::start(Files::default()).await.unwrap();

    let refused = Connection::connect(options(&server), Arc::new(MemoryHostKeys::new(|_| false))).await;
    assert!(matches!(refused, Err(Error::HostKeyRejected)));

    let asked = Arc::new(AtomicUsize::new(0));
    let counter = asked.clone();
    let policy = Arc::new(MemoryHostKeys::new(move |_| {
        counter.fetch_add(1, Ordering::Relaxed);
        true
    }));
    for _ in 0..2 {
        Connection::connect(options(&server), policy.clone()).await.unwrap();
    }
    assert_eq!(asked.load(Ordering::Relaxed), 1);
}

#[tokio::test]
async fn changed_host_key_stops_connection() {
    let first = TestServer::start(Files::default()).await.unwrap();
    let policy = Arc::new(MemoryHostKeys::new(|_| true));
    Connection::connect(options(&first), policy.clone()).await.unwrap();

    // A server with a different key at the same address.
    let port = first.address.port();
    drop(first);
    let mut second = None;
    for _ in 0..50 {
        let options = Options { port, host_key: Some(random_host_key()), ..Default::default() };
        match TestServer::start_with(Files::default(), options).await {
            Ok(server) => {
                second = Some(server);
                break;
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
        }
    }
    let second = second.expect("could not reopen the port");
    let result = Connection::connect(options(&second), policy).await;
    assert!(matches!(result, Err(Error::HostKeyChanged { .. })));
}

#[tokio::test]
async fn browsing_works_while_transfer_runs() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;
    let mut file = sftp.open_read("/site/backup-200mb.bin").await.unwrap();
    let mut buffer = vec![0; 1 << 20];
    let transfer = async {
        for _ in 0..40 {
            assert_eq!(file.read(&mut buffer).await.unwrap(), buffer.len());
        }
    };
    let (_, listed) = tokio::join!(transfer, sftp.list("/big-10000"));
    assert_eq!(listed.unwrap().len(), 10_000);
}

#[test]
fn secrets_are_not_printed() {
    let auth = Auth::Password(Secret::new("top-secret"));
    assert!(!format!("{auth:?}").contains("top-secret"));
}

#[tokio::test]
async fn creates_and_renames_without_overwriting() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;
    sftp.create_dir("/site/yeni klasör").await.unwrap();
    assert!(sftp.list("/site/yeni klasör").await.unwrap().is_empty());
    assert!(matches!(sftp.create_dir("/site/assets").await, Err(Error::AlreadyExists(_))));
    assert!(matches!(sftp.create_dir("/missing/new").await, Err(Error::NotFound(_))));

    for bad in ["", "  ", ".", "..", "a/b", "../site"] {
        assert!(matches!(child_path("/site", bad), Err(Error::InvalidName(_))), "{bad:?}");
    }
    assert_eq!(child_path("/", "..a").unwrap(), "/..a");
}

#[test]
fn understands_typed_paths() {
    let path = |typed| typed_path(typed, "/var/www", "/home/demo");
    assert_eq!(path("/etc/nginx/"), "/etc/nginx");
    assert_eq!(path(" /çalışma günlüğü//a b "), "/çalışma günlüğü/a b");
    assert_eq!(path("site/./assets"), "/var/www/site/assets");
    assert_eq!(path("../log"), "/var/log");
    assert_eq!(path("/../.."), "/");
    assert_eq!(path("~"), "/home/demo");
    assert_eq!(path("~/logs"), "/home/demo/logs");
    // Only the account's own home folder has a short form.
    assert_eq!(path("~backup"), "/var/www/~backup");
    assert_eq!(typed_path("~/x", "/etc", "/"), "/x");
}

#[tokio::test]
async fn creates_empty_files_without_touching_others() {
    let files = Files::sample();
    files.link("/site/broken", "/missing");
    let server = TestServer::start(files.clone()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;
    sftp.create_file("/site/yeni dosya.txt").await.unwrap();
    assert_eq!(files.read_all("/site/yeni dosya.txt").unwrap(), b"");
    for taken in ["/site/index.html", "/site/assets", "/site/broken"] {
        assert!(matches!(sftp.create_file(taken).await, Err(Error::AlreadyExists(_))), "{taken}");
    }
    assert!(files.read_all("/site/index.html").unwrap().starts_with(b"<!doctype"));
    assert!(matches!(sftp.create_file("/missing/new").await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn changes_only_the_chosen_permissions() {
    let files = Files::sample();
    files.bytes("/site/run.sh", "").owned("/site/run.sh", 1000, 0o4750);
    files.bytes("/site/other.txt", "").owned("/site/other.txt", 0, 0o600);
    files.link("/site/link", "/site/index.html");
    let server = TestServer::start(files.clone()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;

    let paths = |names: &[&str]| names.iter().map(|n| format!("/site/{n}")).collect::<Vec<_>>();
    // A link has the permissions of its target.
    let all = paths(&["run.sh", "assets", "link"]);
    assert_eq!(sftp.modes(&all).await.unwrap(), [0o4750, 0o755, 0o644]);
    let (changed, error) = sftp.change_modes(&all, 0o020, 0o005).await;
    assert!(error.is_none());
    assert_eq!((changed, sftp.modes(&all).await.unwrap()), (3, vec![0o4770, 0o770, 0o660]));
    assert_eq!(files.mode("/site/index.html"), 0o660);
    let listed = sftp.list("/site").await.unwrap();
    assert_eq!(listed.iter().find(|e| e.name == "assets").unwrap().mode, 0o770);

    // One that belongs to somebody else does not stop the rest.
    let (changed, error) = sftp.change_modes(&paths(&["other.txt", "missing", "run.sh"]), 0, 0o7270).await;
    assert_eq!((changed, files.mode("/site/run.sh"), files.mode("/site/other.txt")), (1, 0o500, 0o600));
    assert!(matches!(error, Some(Error::PermissionDenied(_))));
    assert!(matches!(sftp.modes(&paths(&["missing"])).await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn deletes_folders_but_never_what_links_point_to() {
    let files = Files::sample();
    files.dir("/site/old").dir("/site/old/a").dir("/site/old/a/b").dir("/site/old/empty");
    for i in 0..300 {
        files.bytes(&format!("/site/old/a/b/{i}"), "x");
    }
    files.link("/site/old/a/to-assets", "/site/assets").link("/site/link", "/site/assets");
    let server = TestServer::start(files).await.unwrap();
    let (_connection, sftp) = connect(&server).await;

    // One item is missing: nothing is deleted.
    let paths = ["/site/old", "/site/missing"].map(String::from);
    assert!(matches!(sftp.remove(&paths, |_, _| {}).await, Err(Error::NotFound(_))));
    assert_eq!(sftp.list("/site/old/a/b").await.unwrap().len(), 300);

    let mut seen = Vec::new();
    let paths = ["/site/old", "/site/link", "/site/index.html"].map(String::from);
    sftp.remove(&paths, |done, total| seen.push((done, total))).await.unwrap();
    assert_eq!((seen[0], *seen.last().unwrap()), ((0, 307), (307, 307)));
    let mut names: Vec<_> = sftp.list("/site").await.unwrap().into_iter().map(|e| e.name).collect();
    names.sort();
    assert_eq!(names, ["assets", "backup-200mb.bin", "backup-5mb.bin", "çalışma günlüğü.txt"]);
    assert_eq!(sftp.walk("/site/assets").await.unwrap().len(), 3);
}

#[tokio::test]
async fn reads_and_writes_whole_files() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = connect(&server).await;

    let long = vec![b'x'; 700_000];
    sftp.write("/site/note.txt", &long).await.unwrap();
    assert_eq!(Storage::from(sftp.clone()).read("/site/note.txt", 700_000).await.unwrap(), long);
    assert!(matches!(Storage::from(sftp.clone()).read("/site/note.txt", 699_999).await, Err(Error::TooLarge(0))));

    // Nothing of the longer content is left.
    sftp.write("/site/note.txt", "kısa".as_bytes()).await.unwrap();
    assert_eq!(Storage::from(sftp.clone()).read("/site/note.txt", 100).await.unwrap(), "kısa".as_bytes());
    sftp.write("/site/note.txt", b"").await.unwrap();
    assert!(Storage::from(sftp.clone()).read("/site/note.txt", 100).await.unwrap().is_empty());
    assert!(matches!(Storage::from(sftp.clone()).read("/site/none", 100).await, Err(Error::NotFound(_))));
}

#[tokio::test]
async fn replaces_files_but_never_folders() {
    for no_posix_rename in [false, true] {
        let files = Files::sample();
        files.dir("/to").dir("/to/assets").bytes("/to/index.html", "old").bytes("/to/icons", "a file");
        let server =
            TestServer::start_with(files, Options { no_posix_rename, ..Default::default() }).await.unwrap();
        let (_connection, sftp) = connect(&server).await;
        let new = server.files.read_all("/site/index.html");

        sftp.replace("/site/index.html", "/to/index.html").await.unwrap();
        assert_eq!(server.files.read_all("/to/index.html"), new);
        assert!(!sftp.exists("/site/index.html").await.unwrap());

        // A folder is never replaced, and never replaces a file.
        for (from, to) in [("/site/assets", "/to/assets"), ("/site/assets/icons", "/to/icons")] {
            assert!(matches!(sftp.replace(from, to).await, Err(Error::AlreadyExists(_))));
            assert!(sftp.exists(from).await.unwrap() && sftp.exists(to).await.unwrap());
        }

        // The old file stays if the new one cannot be moved.
        assert!(matches!(sftp.replace("/site/missing", "/to/index.html").await, Err(Error::NotFound(_))));
        assert_eq!(server.files.read_all("/to/index.html"), new);
        assert_eq!(sftp.list("/to").await.unwrap().len(), 3, "nothing is left aside");
    }
}

#[tokio::test]
async fn overwriting_keeps_permissions_owner_and_links() {
    for no_posix_rename in [false, true] {
        let files = Files::sample();
        files.owned("/site/index.html", 1000, 0o600);
        files.bytes("/site/other.txt", "a longer text of another user").owned("/site/other.txt", 33, 0o664);
        files.link("/site/link.html", "/site/index.html");
        let server =
            TestServer::start_with(files, Options { no_posix_rename, ..Default::default() }).await.unwrap();
        let (_connection, sftp) = connect(&server).await;
        let dir = TempDir::new();
        let local = dir.0.join("new.txt");
        std::fs::write(&local, "new").unwrap();

        for path in ["/site/link.html", "/site/other.txt"] {
            sftp.upload(&local, path, true, |_| {}).await.unwrap();
        }
        assert_eq!(server.files.read_all("/site/index.html").unwrap(), b"new");
        assert_eq!(server.files.mode("/site/index.html"), 0o600);
        assert_eq!(sftp.kind("/site/link.html").await.unwrap(), EntryKind::Symlink);
        assert_eq!(server.files.read_all("/site/other.txt").unwrap(), b"new");
        assert_eq!(server.files.mode("/site/other.txt"), 0o664);
        let names = sftp.list("/site").await.unwrap();
        assert!(names.iter().all(|e| !e.name.contains("butterfile")), "{names:?}");
    }
}
