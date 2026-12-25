//! Uses the Windows shell's own folder drop target instead of simulating the mouse: the code that
//! creates the files and reads their content is the same as Explorer's.
#![cfg(windows)]

use std::{
    path::Path,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use butterfile_core::{Auth, ConnectOptions, Connection, MemoryHostKeys, Secret, Sftp, join_remote};
use butterfile_dragout::{DragEvent, DragFile, prepare};
use butterfile_test_server::{Files, TestServer, USER, generated};
use windows::{
    Win32::{
        Foundation::POINTL,
        System::{
            Ole::{DROPEFFECT_COPY, IDropTarget, OleInitialize},
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::{
            Shell::{BHID_SFUIObject, IShellItem, SHCreateItemFromParsingName},
            WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage},
        },
    },
    core::HSTRING,
};

async fn connect(server: &TestServer) -> Sftp {
    let options = ConnectOptions {
        host: server.address.ip().to_string(),
        port: server.address.port(),
        user: USER.into(),
        auth: Auth::Password(Secret::new(server.password.clone())),
    };
    let connection =
        Connection::connect(options, Arc::new(MemoryHostKeys::new(|_| true))).await.unwrap();
    connection.open_sftp().await.unwrap()
}

/// Drops the `names` items into the `target` folder through the shell and waits for it to finish.
fn drop_into(names: &[&str], dir: &str, target: &Path) -> Vec<DragEvent> {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let ui_thread = std::thread::current().id();
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let (_server, drag) = runtime.block_on(async {
        let server = TestServer::start(Files::sample()).await.unwrap();
        let sftp = connect(&server).await;
        let files = sftp
            .list(dir)
            .await
            .unwrap()
            .into_iter()
            .filter(|entry| names.contains(&entry.name.as_str()))
            .map(|entry| DragFile { remote: join_remote(dir, &entry.name), entry })
            .collect();
        let on_event = Arc::new(move |event| {
            // If network reads ran on the thread that started the drag (the window's thread in the
            // app), the UI would freeze on a slow link.
            let on_ui_thread = std::thread::current().id() == ui_thread;
            assert!(!on_ui_thread || matches!(event, DragEvent::Finished { .. }), "{event:?}");
            drop(tx.lock().unwrap().send(event));
        });
        (server, prepare(sftp.into(), files, on_event).await.unwrap())
    });

    let mut events = Vec::new();
    unsafe {
        OleInitialize(None).unwrap();
        let folder: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(target.as_os_str()), None).unwrap();
        let drop_target: IDropTarget = folder.BindToHandler(None, &BHID_SFUIObject).unwrap();
        let data = drag.data_object().unwrap();
        let point = POINTL::default();
        let mut effect = DROPEFFECT_COPY;
        drop_target.DragEnter(&data, MK_LBUTTON, point, &mut effect).unwrap();
        assert_eq!(effect, DROPEFFECT_COPY, "the shell did not accept the drag");
        drop_target.Drop(&data, MODIFIERKEYS_FLAGS(0), point, &mut effect).unwrap();

        let deadline = Instant::now() + Duration::from_secs(30);
        while !matches!(events.last(), Some(DragEvent::Finished { .. })) {
            assert!(Instant::now() < deadline, "copying did not finish: {:?}", events.last());
            let mut message = MSG::default();
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if let Ok(event) = rx.recv_timeout(Duration::from_millis(5)) {
                events.push(event);
            }
        }
    }
    events
}

struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("butterfile-drag-{name}-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn shell_creates_remote_files_with_exact_content() {
    let temp = TempDir::new("file");
    let events = drop_into(&["backup-5mb.bin", "çalışma günlüğü.txt"], "/site", &temp.0);
    assert_eq!(events.last(), Some(&DragEvent::Finished { ok: true }));

    assert!(std::fs::read(temp.0.join("backup-5mb.bin")).unwrap() == generated(5, 0, 5 << 20));
    assert_eq!(
        std::fs::read_to_string(temp.0.join("çalışma günlüğü.txt")).unwrap(),
        "A name with Turkish letters\n"
    );
    // The modification date must stay as it is on the server.
    let modified = std::fs::metadata(temp.0.join("backup-5mb.bin")).unwrap().modified().unwrap();
    let modified = modified.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert!(modified < 1_766_000_001);
}

#[test]
fn shell_creates_nested_folders() {
    let temp = TempDir::new("folder");
    let events = drop_into(&["assets"], "/site", &temp.0);
    assert_eq!(events.last(), Some(&DragEvent::Finished { ok: true }));
    assert_eq!(
        std::fs::read(temp.0.join("assets/icons/logo.png")).unwrap(),
        generated(3, 0, 48_213)
    );
    assert_eq!(std::fs::read(temp.0.join("assets/site.css")).unwrap(), b"body { margin: 0 }\n");
}
