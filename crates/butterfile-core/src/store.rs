use std::{
    future::Future,
    io::Write,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex},
};

use serde::{Deserialize, Serialize};

use crate::{Error, HostKey, HostKeyPolicy, Result};

/// How to log in. The password itself is not here but in [`crate::Vault`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Login {
    Password,
    Key { path: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub login: Login,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: String,
    pub name: String,
    pub color: String,
    pub open: bool,
    pub servers: Vec<Server>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownHost {
    pub host: String,
    pub port: u16,
    pub fingerprint: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub groups: Vec<Group>,
    pub known_hosts: Vec<KnownHost>,
}

impl Settings {
    pub fn server(&self, id: &str) -> Option<&Server> {
        self.groups.iter().flat_map(|g| &g.servers).find(|s| s.id == id)
    }

    fn trust(&mut self, host: &str, port: u16, fingerprint: &str) {
        self.known_hosts.retain(|k| (k.host.as_str(), k.port) != (host, port));
        self.known_hosts.push(KnownHost { host: host.into(), port, fingerprint: fingerprint.into() });
    }
}

pub fn new_id() -> String {
    format!("{:016x}", rand::random::<u64>())
}

/// Saved servers and approved host keys.
pub struct Store {
    path: Option<PathBuf>,
    settings: Mutex<Settings>,
}

impl Store {
    /// Starts empty if there is no file. An unreadable file is an error: starting empty would
    /// silently forget the approved host keys and wipe the file on the first save.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self> {
        let path = path.into();
        let settings = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| Error::Settings(format!("{} okunamadı: {e}", path.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(Error::Settings(format!("{} açılamadı: {e}", path.display()))),
        };
        Ok(Self { path: Some(path), settings: Mutex::new(settings) })
    }

    pub fn memory() -> Self {
        Self { path: None, settings: Mutex::default() }
    }

    pub fn get(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    /// A change takes effect only if it could be written to disk.
    pub fn update<T>(&self, change: impl FnOnce(&mut Settings) -> Result<T>) -> Result<T> {
        let mut settings = self.settings.lock().unwrap();
        let mut next = settings.clone();
        let result = change(&mut next)?;
        if next != *settings {
            if let Some(path) = &self.path {
                write(path, &next).map_err(|e| Error::Settings(format!("yazılamadı: {e}")))?;
            }
            *settings = next;
        }
        Ok(result)
    }

    /// Called after the user has verified a changed key. Only the given fingerprint is accepted; if
    /// the server presents yet another key in the meantime, the connection still stops.
    pub fn trust(&self, host: &str, port: u16, fingerprint: &str) -> Result<()> {
        self.update(|s| {
            s.trust(host, port, fingerprint);
            Ok(())
        })
    }
}

fn write(path: &Path, settings: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // An interrupted write must not damage the old file.
    let temporary = path.with_extension("json.new");
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(&serde_json::to_vec_pretty(settings)?)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(temporary, path)
}

type Answer = Pin<Box<dyn Future<Output = bool> + Send>>;

/// Policy that keeps approved keys in the [`Store`].
pub struct StoredHostKeys {
    store: Arc<Store>,
    confirm: Box<dyn Fn(HostKey) -> Answer + Send + Sync>,
}

impl StoredHostKeys {
    pub fn new<F>(store: Arc<Store>, confirm: impl Fn(HostKey) -> F + Send + Sync + 'static) -> Self
    where
        F: Future<Output = bool> + Send + 'static,
    {
        Self { store, confirm: Box::new(move |key| Box::pin(confirm(key))) }
    }
}

impl HostKeyPolicy for StoredHostKeys {
    fn known_fingerprint(&self, host: &str, port: u16) -> Option<String> {
        let settings = self.store.settings.lock().unwrap();
        settings
            .known_hosts
            .iter()
            .find(|k| k.host == host && k.port == port)
            .map(|k| k.fingerprint.clone())
    }

    fn confirm_new<'a>(&'a self, key: &'a HostKey) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        (self.confirm)(key.clone())
    }

    fn remember(&self, key: &HostKey) {
        // If it cannot be written, the next connection asks again.
        let _ = self.store.trust(&key.host, key.port, &key.fingerprint);
    }
}
