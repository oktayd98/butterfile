use std::{
    future::Future,
    io::Write,
    path::{Path, PathBuf},
    pin::Pin,
    sync::{Arc, Mutex},
};

use serde::{Deserialize, Serialize};

use crate::{Error, HostKey, HostKeyPolicy, Result, error::io_text};

/// How to log in. The password itself is not here but in [`crate::Vault`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Login {
    Password,
    Key { path: String },
    /// Not a server but S3: `host` is the address of the service, empty for Amazon's, and `user` the
    /// id of the access key.
    S3 { region: String, bucket: String },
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
    /// A group may be empty.
    pub groups: Vec<Group>,
    /// Servers that are in no group.
    pub servers: Vec<Server>,
    pub known_hosts: Vec<KnownHost>,
    /// The user does not want new versions to be installed automatically.
    pub updates_off: bool,
    pub theme: Theme,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    /// Follows the operating system.
    System,
}

impl Settings {
    pub fn server(&self, id: &str) -> Option<&Server> {
        self.groups.iter().flat_map(|g| &g.servers).chain(&self.servers).find(|s| s.id == id)
    }

    fn list(&mut self, group: Option<&str>) -> Result<&mut Vec<Server>> {
        let Some(id) = group else { return Ok(&mut self.servers) };
        let found = self.groups.iter_mut().find(|g| g.id == id);
        found.map(|g| &mut g.servers).ok_or_else(|| Error::Settings("group not found".into()))
    }

    /// Adds or updates a server in `group` (`None`: no group), taking it out of any other place.
    pub fn put_server(&mut self, server: Server, group: Option<&str>) -> Result<()> {
        if let Some(old) = self.list(group)?.iter_mut().find(|s| s.id == server.id) {
            *old = server;
            return Ok(());
        }
        self.remove_server(&server.id);
        self.list(group)?.push(server);
        // Show where it went.
        self.groups.iter_mut().filter(|g| Some(g.id.as_str()) == group).for_each(|g| g.open = true);
        Ok(())
    }

    /// A group left empty stays.
    pub fn remove_server(&mut self, id: &str) {
        self.servers.retain(|s| s.id != id);
        self.groups.iter_mut().for_each(|g| g.servers.retain(|s| s.id != id));
    }

    /// Adds the group or changes it. `members` are all of its servers: the ones that are new here
    /// leave their old place, and the ones that are missing are kept without a group.
    pub fn put_group(&mut self, id: &str, name: String, color: String, members: &[String]) -> Result<()> {
        let at = self.groups.iter().position(|g| g.id == id).unwrap_or_else(|| {
            let id = id.to_owned();
            self.groups.push(Group { id, name: String::new(), color: String::new(), open: true, servers: Vec::new() });
            self.groups.len() - 1
        });
        let group = &mut self.groups[at];
        (group.name, group.color) = (name, color);
        let (kept, left) = std::mem::take(&mut group.servers).into_iter().partition(|s| members.contains(&s.id));
        group.servers = kept;
        self.servers.extend::<Vec<_>>(left);
        for member in members {
            let server = self.server(member).cloned();
            self.put_server(server.ok_or_else(|| Error::Settings("server not found".into()))?, Some(id))?;
        }
        Ok(())
    }

    /// Changes places with the group above or below, if there is one.
    pub fn move_group(&mut self, id: &str, down: bool) {
        let Some(at) = self.groups.iter().position(|g| g.id == id) else { return };
        let to = if down { at + 1 } else { at.wrapping_sub(1) };
        if to < self.groups.len() {
            self.groups.swap(at, to);
        }
    }

    /// The servers of the group are kept, without a group.
    pub fn remove_group(&mut self, id: &str) {
        if let Some(at) = self.groups.iter().position(|g| g.id == id) {
            let group = self.groups.remove(at);
            self.servers.extend(group.servers);
        }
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
                .map_err(|e| Error::Settings(format!("{} could not be read: {e}", path.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => return Err(Error::Settings(format!("{} could not be opened: {}", path.display(), io_text(&e)))),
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
                write(path, &next).map_err(|e| Error::Settings(format!("could not be written: {}", io_text(&e))))?;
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
