use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use butterfile_core::{Connection, Error, Secret, Storage, Store, Transfers, Vault};
use serde::Serialize;
use tokio::sync::oneshot;

use crate::terminal::OpenTerminal;

pub struct Session {
    /// S3 has none; each request stands alone.
    pub connection: Option<Connection>,
    pub storage: Storage,
    pub home: String,
}

impl Session {
    pub fn is_closed(&self) -> bool {
        self.connection.as_ref().is_some_and(Connection::is_closed)
    }
}

pub struct App {
    /// Why the settings file could not be read; nothing is overwritten in that case.
    store: Result<Arc<Store>, String>,
    pub vault: Arc<Vault>,
    pub transfers: Transfers,
    /// Keyed by server id. Tabs of the same server share one connection.
    pub sessions: Mutex<HashMap<String, Arc<Session>>>,
    pub terminals: Mutex<HashMap<u64, Arc<OpenTerminal>>>,
    pub questions: Mutex<HashMap<u64, oneshot::Sender<bool>>>,
    pub login_questions: Mutex<HashMap<u64, oneshot::Sender<Vec<Secret>>>>,
    /// Files being copied out by a drag.
    pub drags: Mutex<HashSet<u64>>,
    /// Stops the running delete. The UI runs one at a time.
    pub removal: Mutex<Option<oneshot::Sender<()>>>,
    next: AtomicU64,
}

impl App {
    pub fn new(store: Result<Store, String>, vault: Vault, transfers: Transfers) -> Self {
        Self {
            store: store.map(Arc::new),
            vault: Arc::new(vault),
            transfers,
            sessions: Mutex::default(),
            terminals: Mutex::default(),
            questions: Mutex::default(),
            login_questions: Mutex::default(),
            drags: Mutex::default(),
            removal: Mutex::default(),
            next: AtomicU64::new(1),
        }
    }

    pub fn next(&self) -> u64 {
        self.next.fetch_add(1, Ordering::Relaxed)
    }

    /// Uploads, downloads and drags that closing the app would cut off.
    pub fn running(&self) -> usize {
        self.transfers.active() + self.drags.lock().unwrap().len()
    }

    pub fn store(&self) -> Answer<&Arc<Store>> {
        self.store.as_ref().map_err(|message| Failure::new("settings", message))
    }

    pub fn session(&self, server: &str) -> Answer<Arc<Session>> {
        let sessions = self.sessions.lock().unwrap();
        sessions
            .get(server)
            .filter(|s| !s.is_closed())
            .cloned()
            .ok_or_else(|| Failure::new("closed", "not connected to the server"))
    }
}

/// Error sent to the UI: `code` selects the behavior, `message` is shown to the user.
#[derive(Debug, Serialize)]
pub struct Failure {
    pub code: &'static str,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presented: Option<String>,
}

pub type Answer<T> = Result<T, Failure>;

impl Failure {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), expected: None, presented: None }
    }
}

impl From<Error> for Failure {
    fn from(error: Error) -> Self {
        let code = match &error {
            Error::AuthRejected(_) | Error::LoginTimeout | Error::AccessKey(_) => "auth",
            Error::Key(_) | Error::PassphraseNeeded | Error::WrongPassphrase => "key",
            // The user said no; there is nothing to explain.
            Error::HostKeyRejected | Error::LoginCancelled => "rejected",
            Error::HostKeyChanged { .. } => "hostKeyChanged",
            Error::AlreadyExists(_) => "exists",
            Error::InvalidName(_) => "name",
            Error::NotFound(_) => "notFound",
            Error::PermissionDenied(_) => "denied",
            Error::TerminalDenied => "noTerminal",
            Error::Settings(_) => "settings",
            Error::Vault(_) => "vault",
            _ => "failed",
        };
        let message = error.to_string();
        let (expected, presented) = match error {
            Error::HostKeyChanged { expected, presented } => (Some(expected), Some(presented)),
            _ => (None, None),
        };
        Self { code, message, expected, presented }
    }
}
