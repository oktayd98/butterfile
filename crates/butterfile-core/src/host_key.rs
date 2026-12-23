use std::{
    collections::HashMap,
    future::Future,
    pin::Pin,
    sync::Mutex,
};

/// The key presented by the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostKey {
    pub host: String,
    pub port: u16,
    pub algorithm: String,
    /// In OpenSSH format, for example `SHA256:...`.
    pub fingerprint: String,
}

/// Keeps saved keys and first-connection approval separate from the UI. There is deliberately no
/// callback for a changed key: the connection always stops.
pub trait HostKeyPolicy: Send + Sync {
    fn known_fingerprint(&self, host: &str, port: u16) -> Option<String>;
    /// Called only when the server is seen for the first time.
    fn confirm_new<'a>(&'a self, key: &'a HostKey) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>>;
    fn remember(&self, key: &HostKey);
}

type Confirm = Box<dyn Fn(&HostKey) -> bool + Send + Sync>;

/// In-memory policy, for tests.
pub struct MemoryHostKeys {
    known: Mutex<HashMap<(String, u16), String>>,
    confirm: Confirm,
}

impl MemoryHostKeys {
    pub fn new(confirm: impl Fn(&HostKey) -> bool + Send + Sync + 'static) -> Self {
        Self { known: Mutex::default(), confirm: Box::new(confirm) }
    }
}

impl HostKeyPolicy for MemoryHostKeys {
    fn known_fingerprint(&self, host: &str, port: u16) -> Option<String> {
        self.known.lock().unwrap().get(&(host.to_owned(), port)).cloned()
    }

    fn confirm_new<'a>(&'a self, key: &'a HostKey) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async move { (self.confirm)(key) })
    }

    fn remember(&self, key: &HostKey) {
        self.known
            .lock()
            .unwrap()
            .insert((key.host.clone(), key.port), key.fingerprint.clone());
    }
}
