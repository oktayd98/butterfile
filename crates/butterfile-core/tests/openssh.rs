//! The same operations against a real OpenSSH server instead of the built-in test server. Set
//! `BUTTERFILE_OPENSSH="host port user folder key-file [passphrase]"` (the parts have no spaces) and
//! run with `--ignored`. Everything is written to a new folder inside `folder` and deleted at the end.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use butterfile_core::{
    Auth, ConnectOptions, Connection, EntryKind, Error, MemoryHostKeys, Secret, Sftp, Storage, TransferState, Transfers,
};

struct Target {
    options: ConnectOptions,
    folder: String,
}

fn target() -> Target {
    let text = std::env::var("BUTTERFILE_OPENSSH").expect("BUTTERFILE_OPENSSH is not set");
    let parts: Vec<_> = text.split_whitespace().collect();
    let options = ConnectOptions {
        host: parts[0].into(),
        port: parts[1].parse().unwrap(),
        user: parts[2].into(),
        auth: Auth::KeyFile { path: parts[4].into(), passphrase: parts.get(5).map(|p| Secret::new(*p)) },
    };
    Target { options, folder: parts[3].into() }
}

async fn connect(options: ConnectOptions) -> Result<Connection, Error> {
    Connection::connect(options, Arc::new(MemoryHostKeys::new(|_| true))).await
}

/// A new remote folder and a new local one.
async fn start(name: &str) -> (Connection, Sftp, String, PathBuf) {
    let Target { options, folder } = target();
    let connection = connect(options).await.unwrap();
    let sftp = connection.open_sftp().await.unwrap();
    let unique = format!("butterfile-openssh-{name}-{}", std::process::id());
    let remote = format!("{folder}/{unique}");
    sftp.create_dir(&remote).await.unwrap();
    let local = std::env::temp_dir().join(unique);
    std::fs::create_dir(&local).unwrap();
    (connection, sftp, remote, local)
}

async fn finish(sftp: &Sftp, remote: String, local: PathBuf) {
    sftp.remove(&[remote.clone()], |_, _| {}).await.unwrap();
    assert!(!sftp.exists(&remote).await.unwrap());
    std::fs::remove_dir_all(local).unwrap();
}

#[tokio::test]
#[ignore = "needs a real server"]
async fn keys_are_checked() {
    let Target { options, .. } = target();
    connect(options.clone()).await.unwrap().disconnect().await.unwrap();
    let stranger = ConnectOptions { user: "nobody-here".into(), ..options.clone() };
    assert!(matches!(connect(stranger).await, Err(Error::AuthRejected(_))));
    let password = ConnectOptions { auth: Auth::Password(Secret::new("wrong")), ..options.clone() };
    assert!(matches!(connect(password).await, Err(Error::AuthRejected(_))));
    let Auth::KeyFile { path, passphrase } = options.auth.clone() else { unreachable!() };
    let with = |path: PathBuf, passphrase| ConnectOptions { auth: Auth::KeyFile { path, passphrase }, ..options.clone() };
    if passphrase.is_some() {
        assert!(matches!(connect(with(path.clone(), None)).await, Err(Error::PassphraseNeeded)));
        let wrong = Some(Secret::new("not this one"));
        assert!(matches!(connect(with(path, wrong)).await, Err(Error::WrongPassphrase)));
    }
    let missing = connect(with("missing-key-file".into(), None)).await.err().unwrap();
    assert!(missing.to_string().contains("not found"), "{missing}");
}

#[tokio::test]
#[ignore = "needs a real server"]
async fn files_and_folders() {
    let (_connection, sftp, remote, local) = start("files").await;
    let at = |name: &str| format!("{remote}/{name}");
    assert!(sftp.canonicalize(".").await.unwrap().starts_with('/'));

    // Several requests long, and not a multiple of a block.
    let data: Vec<u8> = (0..20_000_003u32).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
    let source = local.join("çalışma günlüğü.bin");
    std::fs::write(&source, &data).unwrap();
    let began = Instant::now();
    sftp.upload(&source, &at("çalışma günlüğü.bin"), false, |_| {}).await.unwrap();
    let up = began.elapsed();
    let back = local.join("back.bin");
    let began = Instant::now();
    Storage::from(sftp.clone()).download(&at("çalışma günlüğü.bin"), &back, false, |_| {}).await.unwrap();
    println!("20 MB: up {up:?}, down {:?}", began.elapsed());
    assert!(std::fs::read(&back).unwrap() == data);

    let small = local.join("small.txt");
    std::fs::write(&small, "small").unwrap();
    let taken = sftp.upload(&small, &at("çalışma günlüğü.bin"), false, |_| {}).await;
    assert!(matches!(taken, Err(Error::AlreadyExists(_))), "{taken:?}");
    sftp.upload(&small, &at("çalışma günlüğü.bin"), true, |_| {}).await.unwrap();
    let entry = sftp.stat(&at("çalışma günlüğü.bin")).await.unwrap();
    assert_eq!((entry.kind, entry.size), (EntryKind::File, 5));
    assert!(entry.modified.is_some());
    sftp.upload(&small, &at("empty"), false, |_| {}).await.unwrap();

    let again = sftp.create_dir(&remote).await;
    assert!(matches!(again, Err(Error::AlreadyExists(_))), "{again:?}");
    sftp.create_dir(&at("Yeni İş")).await.unwrap();
    sftp.rename(&at("empty"), &at("Yeni İş/moved.txt")).await.unwrap();
    let onto = sftp.rename(&at("çalışma günlüğü.bin"), &at("Yeni İş/moved.txt")).await;
    assert!(matches!(onto, Err(Error::AlreadyExists(_))), "{onto:?}");
    sftp.replace(&at("çalışma günlüğü.bin"), &at("Yeni İş/moved.txt")).await.unwrap();
    let names: Vec<_> = sftp.list(&remote).await.unwrap().into_iter().map(|e| (e.name, e.kind)).collect();
    assert_eq!(names, [("Yeni İş".to_string(), EntryKind::Dir)]);
    println!("{:?}", sftp.list(&at("Yeni İş")).await.unwrap());

    assert!(matches!(sftp.list(&at("missing")).await, Err(Error::NotFound(_))));
    assert!(matches!(Storage::from(sftp.clone()).download(&at("missing"), &local.join("x"), false, |_| {}).await, Err(Error::NotFound(_))));
    finish(&sftp, remote, local).await;
}

#[tokio::test]
#[ignore = "needs a real server"]
async fn many_files_through_the_queue() {
    let (_connection, sftp, remote, local) = start("queue").await;
    let source = local.join("tree");
    for dir in 0..10 {
        std::fs::create_dir_all(source.join(format!("d{dir}/sub"))).unwrap();
        for file in 0..50 {
            std::fs::write(source.join(format!("d{dir}/sub/f{file}")), format!("{dir}-{file}")).unwrap();
        }
    }
    let last = Arc::new(Mutex::new(None));
    let transfers = Transfers::new({
        let last = last.clone();
        move |t| *last.lock().unwrap() = Some(t.clone())
    });
    let done = async || {
        for _ in 0..4000 {
            let state = last.lock().unwrap().clone();
            match state {
                Some(t) if t.state == TransferState::Done => {
                    *last.lock().unwrap() = None;
                    return t.files_done;
                }
                Some(t) if matches!(t.state, TransferState::Failed | TransferState::Conflict) => panic!("{t:?}"),
                _ => tokio::time::sleep(Duration::from_millis(10)).await,
            }
        }
        panic!("the transfer did not finish: {:?}", last.lock().unwrap());
    };

    let began = Instant::now();
    transfers.upload(sftp.clone(), "s", vec![source], &remote);
    assert_eq!(done().await, 500);
    let up = began.elapsed();
    let back = local.join("back");
    std::fs::create_dir(&back).unwrap();
    let began = Instant::now();
    transfers.download(sftp.clone(), "s", vec![format!("{remote}/tree")], back.clone());
    assert_eq!(done().await, 500);
    println!("500 files: up {up:?}, down {:?}", began.elapsed());
    assert_eq!(std::fs::read_to_string(back.join("tree/d7/sub/f31")).unwrap(), "7-31");
    let began = Instant::now();
    finish(&sftp, remote, local).await;
    println!("deleting them: {:?}", began.elapsed());
}

#[tokio::test]
#[ignore = "needs a real server"]
async fn terminal_works_beside_files() {
    let (connection, sftp, remote, local) = start("terminal").await;
    let (terminal, mut output) = connection.open_terminal(80, 24).await.unwrap();
    let mut seen = String::new();
    let mut read_until = async |wanted: &str| {
        while !seen.contains(wanted) {
            let next = tokio::time::timeout(Duration::from_secs(20), output.next()).await;
            let next = next.unwrap_or_else(|_| panic!("no {wanted:?} in {seen:?}"));
            seen.push_str(&String::from_utf8_lossy(&next.expect("the shell closed early")));
        }
    };
    // The shell must not keep these commands. The sum keeps the echo of the command from matching.
    terminal.write("unset HISTFILE; echo ready-$((40+2)) dünya; tty\r").await.unwrap();
    read_until("ready-42 dünya").await;
    terminal.resize(132, 43).await.unwrap();
    terminal.write("sleep 0.5; echo size-$(stty size | tr ' ' x)\r").await.unwrap();
    read_until("size-43x132").await;
    terminal.write("seq 200000; echo end-$((1+1))\r").await.unwrap();
    assert!(sftp.list(&remote).await.unwrap().is_empty());
    read_until("end-2").await;
    terminal.write("exit\r").await.unwrap();
    while let Some(_rest) = tokio::time::timeout(Duration::from_secs(10), output.next()).await.expect("exit") {}
    assert!(!connection.is_closed());
    finish(&sftp, remote, local).await;
}
