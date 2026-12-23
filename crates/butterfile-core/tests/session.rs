//! Terminal, lost connections, saved settings, and the upload queue.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use butterfile_core::{
    Auth, ConnectOptions, Connection, Direction, EntryKind, Error, Group, Login, Secret, Server, Settings, Sftp, Store, StoredHostKeys,
    TerminalOutput, Transfer, TransferState, Transfers, Vault, list_local, local_roots,
};
use butterfile_test_server::{Files, Options, TestServer, USER, generated, random_host_key};

struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("butterfile-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn options(server: &TestServer) -> ConnectOptions {
    ConnectOptions {
        host: server.address.ip().to_string(),
        port: server.address.port(),
        user: USER.into(),
        auth: Auth::Password(Secret::new(server.password.clone())),
    }
}

async fn connect(server: &TestServer, store: &Arc<Store>, accept: bool) -> Result<Connection, Error> {
    let policy = StoredHostKeys::new(store.clone(), move |_| async move { accept });
    Connection::connect(options(server), Arc::new(policy)).await
}

async fn sftp(server: &TestServer) -> (Connection, Sftp) {
    let connection = connect(server, &Arc::new(Store::memory()), true).await.unwrap();
    let sftp = connection.open_sftp().await.unwrap();
    (connection, sftp)
}

async fn read_until(output: &mut TerminalOutput, wanted: &str) -> String {
    let mut seen = String::new();
    while !seen.contains(wanted) {
        let next = tokio::time::timeout(Duration::from_secs(10), output.next()).await.expect("no output");
        seen.push_str(&String::from_utf8_lossy(&next.expect("the shell closed early")));
    }
    seen
}

#[tokio::test]
async fn terminal_shares_the_connection_and_reports_exit() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (connection, sftp) = sftp(&server).await;
    let (terminal, mut output) = connection.open_terminal(80, 24).await.unwrap();

    terminal.write("echo hello dünya\r").await.unwrap();
    read_until(&mut output, "\nhello dünya\r\n").await;
    terminal.resize(120, 40).await.unwrap();
    // Large unread output must not block file operations.
    terminal.write("seq 200000\r").await.unwrap();
    assert!(!sftp.list("/site").await.unwrap().is_empty());
    read_until(&mut output, "\n200000\r\n").await;

    terminal.write("exit\r").await.unwrap();
    while let Some(_rest) = output.next().await {}
    assert!(output.next().await.is_none());
}

#[tokio::test]
async fn closed_resolves_on_disconnect() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (connection, _sftp) = sftp(&server).await;
    let waiting = tokio::spawn({
        let connection = connection.clone();
        async move { connection.closed().await }
    });
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!waiting.is_finished());
    connection.disconnect().await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), waiting).await.expect("the close was not reported").unwrap();
}

#[tokio::test]
async fn home_folder_is_resolved() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = sftp(&server).await;
    assert_eq!(sftp.canonicalize("/site/../incoming").await.unwrap(), "/incoming");
}

#[tokio::test]
async fn host_keys_are_saved_and_a_changed_key_stops_until_trusted() {
    let dir = TempDir::new("key");
    let path = dir.0.join("settings.json");
    let first = TestServer::start(Files::sample()).await.unwrap();
    let store = Arc::new(Store::open(&path).unwrap());

    assert!(matches!(connect(&first, &store, false).await, Err(Error::HostKeyRejected)));
    assert!(store.get().known_hosts.is_empty());
    connect(&first, &store, true).await.unwrap();

    // Reopened settings must know the key and not ask again.
    let store = Arc::new(Store::open(&path).unwrap());
    connect(&first, &store, false).await.unwrap();

    let port = first.address.port();
    drop(first);
    let options = || Options { port, host_key: Some(random_host_key()), ..Default::default() };
    let mut second = TestServer::start_with(Files::sample(), options()).await;
    for _ in 0..50 {
        if second.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        second = TestServer::start_with(Files::sample(), options()).await;
    }
    let second = second.unwrap();
    // Even if the user would say yes, a changed key is not asked about; the connection stops.
    let Err(Error::HostKeyChanged { presented, .. }) = connect(&second, &store, true).await else {
        panic!("the changed key was not noticed");
    };
    assert_eq!(presented, second.fingerprint);
    store.trust("127.0.0.1", port, &presented).unwrap();
    connect(&second, &store, false).await.unwrap();
}

#[test]
fn settings_hold_no_password_and_a_broken_file_is_not_overwritten() {
    let dir = TempDir::new("settings");
    let path = dir.0.join("sub/settings.json");
    let store = Store::open(&path).unwrap();
    let vault = Vault::memory();
    vault.set("s1", Secret::new("top-secret")).unwrap();
    store
        .update(|s| {
            s.groups.push(Group {
                id: "g1".into(),
                name: "Production".into(),
                color: "red".into(),
                open: true,
                servers: vec![Server {
                    id: "s1".into(),
                    name: "web-01".into(),
                    host: "example.com".into(),
                    port: 22,
                    user: "deploy".into(),
                    login: Login::Password,
                }],
            });
            Ok(())
        })
        .unwrap();
    assert_eq!(Store::open(&path).unwrap().get(), store.get());
    assert!(!std::fs::read_to_string(&path).unwrap().contains("secret"));

    std::fs::write(&path, "{ broken").unwrap();
    assert!(matches!(Store::open(&path), Err(Error::Settings(_))));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ broken");
}

#[test]
fn servers_move_between_groups_and_groups_may_be_empty() {
    let server = |id: &str| Server {
        id: id.into(),
        name: id.into(),
        host: "example.com".into(),
        port: 22,
        user: "deploy".into(),
        login: Login::Password,
    };
    // Written by a version that had no servers without a group.
    let mut settings: Settings = serde_json::from_str(
        r#"{"groups":[{"id":"g1","name":"A","color":"red","open":false,"servers":[]}],"knownHosts":[]}"#,
    )
    .unwrap();
    settings.put_server(server("s1"), None).unwrap();
    settings.put_server(server("s2"), None).unwrap();
    settings.put_server(server("s1"), Some("g1")).unwrap();
    assert_eq!((settings.servers.len(), settings.groups[0].servers.len()), (1, 1));
    assert!(settings.groups[0].open);
    assert!(settings.server("s1").is_some() && settings.server("s2").is_some());

    // An unknown group changes nothing.
    assert!(settings.put_server(server("s1"), Some("missing")).is_err());
    assert_eq!(settings.groups[0].servers.len(), 1);

    settings.put_server(server("s1"), None).unwrap();
    assert!(settings.groups[0].servers.is_empty());
    settings.put_server(server("s1"), Some("g1")).unwrap();
    settings.remove_group("g1");
    assert!(settings.groups.is_empty());
    assert_eq!(settings.servers.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["s2", "s1"]);
}

/// Writes to and deletes from the real operating system vault; run by hand.
#[test]
#[ignore = "adds a temporary entry to this computer's password vault"]
fn system_vault_round_trip() {
    let id = format!("test-{}", butterfile_core::new_id());
    let vault = Vault::System;
    assert!(vault.get(&id).unwrap().is_none());
    vault.set(&id, Secret::new("ğüş-123")).unwrap();
    let found = vault.get(&id).unwrap().is_some();
    vault.delete(&id).unwrap();
    assert!(found);
    assert!(vault.get(&id).unwrap().is_none());
}

struct Watched {
    transfers: Transfers,
    seen: Arc<Mutex<Vec<Transfer>>>,
}

impl Watched {
    fn new() -> Self {
        let seen: Arc<Mutex<Vec<Transfer>>> = Arc::default();
        let transfers = Transfers::new({
            let seen = seen.clone();
            move |t| seen.lock().unwrap().push(t.clone())
        });
        Self { transfers, seen }
    }

    fn last(&self) -> Option<Transfer> {
        self.seen.lock().unwrap().last().cloned()
    }

    async fn reach(&self, state: TransferState) -> Transfer {
        for _ in 0..1000 {
            if let Some(last) = self.last().filter(|t| t.state == state) {
                return last;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{state:?} expected, got: {:?}", self.last());
    }
}

#[tokio::test]
async fn uploads_folders_and_asks_before_overwriting() {
    let server = TestServer::start(Files::sample()).await.unwrap();
    let (_connection, sftp) = sftp(&server).await;
    let dir = TempDir::new("upload");
    let site = dir.0.join("site");
    std::fs::create_dir_all(site.join("new/sub")).unwrap();
    std::fs::write(site.join("index.html"), "new content ç").unwrap();
    std::fs::write(site.join("new/sub/a.txt"), "a").unwrap();

    let watched = Watched::new();
    let id = watched.transfers.upload(sftp.clone(), "s1", vec![site], "/");
    let stopped = watched.reach(TransferState::Conflict).await;
    assert!(stopped.message.unwrap().contains("index.html"));
    // Nothing may have been written while waiting for the decision.
    assert!(!sftp.exists("/site/new").await.unwrap());

    watched.transfers.retry(id, sftp.clone(), true);
    let done = watched.reach(TransferState::Done).await;
    assert_eq!((done.files_done, done.files_total), (2, 2));
    assert_eq!(done.done, done.total);
    assert_eq!(sftp.stat("/site/index.html").await.unwrap().size, "new content ç".len() as u64);
    assert!(sftp.exists("/site/new/sub/a.txt").await.unwrap());
    assert!(sftp.exists("/site/assets").await.unwrap());
    assert!(watched.transfers.forget(id));
}

#[tokio::test]
async fn pause_stops_progress_and_cancel_removes_the_partial_file() {
    // The latency makes the job last long enough to be paused.
    let options = Options { one_way_latency: Duration::from_millis(20), ..Default::default() };
    let server = TestServer::start_with(Files::sample(), options).await.unwrap();
    let (_connection, sftp) = sftp(&server).await;
    let dir = TempDir::new("pause");
    let big = dir.0.join("big.bin");
    std::fs::File::create(&big).unwrap().set_len(400 << 20).unwrap();

    let watched = Watched::new();
    let id = watched.transfers.upload(sftp.clone(), "s1", vec![big], "/incoming");
    for _ in 0..1000 {
        if watched.last().is_some_and(|t| t.done > 0) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    watched.transfers.pause(id);
    let paused = watched.reach(TransferState::Paused).await;
    assert!(paused.done < paused.total);
    assert!(!watched.transfers.forget(id));
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(watched.last().unwrap(), paused);

    watched.transfers.resume(id);
    for _ in 0..1000 {
        if watched.last().unwrap().done > paused.done {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(watched.last().unwrap().done > paused.done);

    watched.transfers.cancel(id);
    watched.reach(TransferState::Cancelled).await;
    assert!(!sftp.exists("/incoming/big.bin").await.unwrap());
}

/// One by one, 300 files would need more than 900 round trips of 40 ms.
#[tokio::test]
async fn many_small_files_are_fast_on_a_slow_link_and_can_be_cancelled() {
    let options = Options { one_way_latency: Duration::from_millis(20), ..Default::default() };
    let server = TestServer::start_with(Files::sample(), options).await.unwrap();
    let (_connection, sftp) = sftp(&server).await;
    let dir = TempDir::new("small");
    let tree = dir.0.join("tree");
    for i in 0..300 {
        let folder = tree.join(format!("{}/sub", i % 6));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(i.to_string()), format!("content {i}")).unwrap();
    }

    let watched = Watched::new();
    let started = Instant::now();
    let id = watched.transfers.upload(sftp.clone(), "s1", vec![tree], "/incoming");
    while watched.last().is_none_or(|t| t.files_done < 40) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    watched.transfers.cancel(id);
    let stopped = watched.reach(TransferState::Cancelled).await;
    let files = async |root: &str| {
        let found = sftp.walk(root).await.unwrap();
        found.into_iter().map(|i| i.entry).filter(|e| e.kind == EntryKind::File).collect::<Vec<_>>()
    };
    // Every file that is there is complete, and the finished ones are known.
    let left = files("/incoming/tree").await;
    assert!(left.iter().all(|f| f.size == format!("content {}", f.name).len() as u64), "{left:?}");
    assert!(left.len() < 300 && left.len() == stopped.files_done, "{} {stopped:?}", left.len());

    watched.transfers.retry(id, sftp.clone(), false);
    let done = watched.reach(TransferState::Done).await;
    assert_eq!((done.files_done, done.done), (300, done.total));
    assert_eq!(files("/incoming/tree").await.len(), 300);

    let back = dir.0.join("back");
    std::fs::create_dir(&back).unwrap();
    let watched = Watched::new();
    watched.transfers.download(sftp.clone(), "s1", vec!["/incoming/tree".into()], back.clone());
    let done = watched.reach(TransferState::Done).await;
    assert_eq!((done.files_done, done.done), (300, done.total));
    assert_eq!(std::fs::read_to_string(back.join("tree/5/sub/299")).unwrap(), "content 299");
    assert!(started.elapsed() < Duration::from_secs(30), "{:?}", started.elapsed());
}

#[tokio::test]
async fn downloads_folders_and_asks_before_overwriting() {
    let files = Files::sample();
    // On Windows both names become `a_b.txt`; neither file may be lost.
    files.bytes("/site/assets/a:b.txt", "colon").bytes("/site/assets/a?b.txt", "question");
    let server = TestServer::start(files).await.unwrap();
    let (_connection, sftp) = sftp(&server).await;
    let dir = TempDir::new("download");
    std::fs::write(dir.0.join("index.html"), "mine").unwrap();

    let watched = Watched::new();
    let sources = vec!["/site/index.html".into(), "/site/assets".into()];
    let id = watched.transfers.download(sftp.clone(), "s1", sources, dir.0.clone());
    let stopped = watched.reach(TransferState::Conflict).await;
    assert_eq!(stopped.direction, Direction::Download);
    assert!(stopped.message.unwrap().contains("index.html"));
    // Nothing may have been written while waiting for the decision.
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    assert_eq!(std::fs::read(dir.0.join("index.html")).unwrap(), b"mine");

    watched.transfers.retry(id, sftp.clone(), true);
    let done = watched.reach(TransferState::Done).await;
    assert_eq!((done.files_done, done.files_total), (5, 5));
    assert_eq!(done.done, done.total);
    assert_ne!(std::fs::read(dir.0.join("index.html")).unwrap(), b"mine");
    let logo = dir.0.join("assets/icons/logo.png");
    assert_eq!(std::fs::read(&logo).unwrap(), generated(3, 0, 48_213));
    let date = std::fs::metadata(&logo).unwrap().modified().unwrap();
    let date = date.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let remote = sftp.list("/site/assets/icons").await.unwrap();
    assert_eq!(Some(date as u32), remote[0].modified);
    if cfg!(windows) {
        let mut both = ["a_b.txt", "a_b (2).txt"].map(|n| std::fs::read(dir.0.join("assets").join(n)).unwrap());
        both.sort();
        assert_eq!(both, [b"colon".to_vec(), b"question".to_vec()]);
    }
}

#[tokio::test]
async fn cancelling_a_download_leaves_nothing_behind() {
    let options = Options { one_way_latency: Duration::from_millis(20), ..Default::default() };
    let server = TestServer::start_with(Files::sample(), options).await.unwrap();
    let (_connection, sftp) = sftp(&server).await;
    let dir = TempDir::new("cancel");

    let watched = Watched::new();
    let id = watched.transfers.download(sftp, "s1", vec!["/site/backup-200mb.bin".into()], dir.0.clone());
    for _ in 0..1000 {
        if watched.last().is_some_and(|t| t.done > 0) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    watched.transfers.cancel(id);
    watched.reach(TransferState::Cancelled).await;
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0);
}

#[test]
fn local_folders_are_listed_without_hidden_items() {
    let dir = TempDir::new("local");
    std::fs::create_dir(dir.0.join("sub")).unwrap();
    std::fs::write(dir.0.join("çay.txt"), "12345").unwrap();
    let mut found = list_local(&dir.0).unwrap();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    let seen: Vec<_> = found.iter().map(|e| (e.name.as_str(), e.kind, e.size)).collect();
    assert_eq!(seen, [("sub", EntryKind::Dir, 0), ("çay.txt", EntryKind::File, 5)]);
    assert!(found[1].modified.is_some());

    let hidden = dir.0.join(".secret");
    std::fs::write(&hidden, "").unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("attrib").arg("+h").arg(&hidden).status().unwrap().success());
    assert_eq!(list_local(&dir.0).unwrap().len(), 2);

    assert!(matches!(list_local(&dir.0.join("missing")), Err(Error::NotFound(_))));
    assert!(local_roots().iter().any(|root| dir.0.starts_with(root)));
}
