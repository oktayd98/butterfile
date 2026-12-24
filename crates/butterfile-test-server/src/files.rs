use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
};

use russh_sftp::protocol::{FileAttributes, FileMode, StatusCode};

#[derive(Clone)]
pub enum Node {
    Dir,
    Bytes(Arc<Mutex<Vec<u8>>>),
    /// A symbolic link to a full path.
    Link(String),
    /// Content is computed while reading; gigabytes of files use no memory.
    Generated { size: u64, seed: u64 },
}

/// In-memory file tree. Clones point to the same tree.
#[derive(Clone)]
pub struct Files(Arc<Mutex<HashMap<String, BTreeMap<String, Node>>>>, Arc<Mutex<HashMap<String, Meta>>>);

/// Set only for files that differ from the default.
#[derive(Clone, Copy)]
struct Meta {
    uid: u32,
    gid: u32,
    mode: u32,
}

const DEFAULT: Meta = Meta { uid: 1000, gid: 33, mode: 0o644 };

/// Repeatable content that depends on the seed, starting at `offset`.
pub fn generated(seed: u64, offset: u64, len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + 16);
    let first = offset / 8;
    let skip = (offset % 8) as usize;
    let mut word = first;
    while out.len() < len + skip {
        let mixed = (word ^ seed).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(23);
        out.extend_from_slice(&mixed.to_le_bytes());
        word += 1;
    }
    out.drain(..skip);
    out.truncate(len);
    out
}

fn split(path: &str) -> (&str, &str) {
    let path = path.trim_end_matches('/');
    match path.rsplit_once('/') {
        Some(("", name)) => ("/", name),
        Some((dir, name)) => (dir, name),
        None => ("/", path),
    }
}

pub fn normalize(path: &str) -> String {
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    format!("/{}", parts.join("/"))
}

impl Default for Files {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(HashMap::from([("/".to_owned(), BTreeMap::new())]))), Arc::default())
    }
}

impl Files {
    /// Sample content used by the app and the measurements.
    pub fn sample() -> Self {
        let files = Self::default();
        files.dir("/site").dir("/site/assets").dir("/site/assets/icons").dir("/incoming");
        files.bytes("/site/index.html", "<!doctype html>\n<h1>Butterfile</h1>\n");
        files.bytes("/site/çalışma günlüğü.txt", "A name with Turkish letters\n");
        files.bytes("/site/assets/site.css", "body { margin: 0 }\n");
        files.generated("/site/assets/icons/logo.png", 48_213, 3);
        files.generated("/site/backup-5mb.bin", 5 << 20, 5);
        files.generated("/site/backup-200mb.bin", 200 << 20, 200);
        files.big_dir("/big-10000", 10_000);
        files.big_dir("/big-50000", 50_000);
        files
    }

    pub fn dir(&self, path: &str) -> &Self {
        let mut dirs = self.0.lock().unwrap();
        let (parent, name) = split(path);
        dirs.get_mut(parent).expect("no parent folder").insert(name.to_owned(), Node::Dir);
        dirs.insert(path.to_owned(), BTreeMap::new());
        drop(dirs);
        self
    }

    pub fn bytes(&self, path: &str, content: impl Into<Vec<u8>>) -> &Self {
        self.put(path, Node::Bytes(Arc::new(Mutex::new(content.into()))))
    }

    pub fn link(&self, path: &str, target: &str) -> &Self {
        self.put(path, Node::Link(target.into()))
    }

    pub fn generated(&self, path: &str, size: u64, seed: u64) -> &Self {
        self.put(path, Node::Generated { size, seed })
    }

    /// Changes the owner and permissions of a file.
    pub fn owned(&self, path: &str, uid: u32, mode: u32) -> &Self {
        self.1.lock().unwrap().insert(path.into(), Meta { uid, mode, ..DEFAULT });
        self
    }

    pub fn mode(&self, path: &str) -> u32 {
        self.1.lock().unwrap().get(path).unwrap_or(&DEFAULT).mode
    }

    /// Like a server where the account is not the administrator: the owner cannot be changed.
    pub(crate) fn change(&self, path: &str, attrs: &FileAttributes) -> Result<(), StatusCode> {
        let path = &self.resolve(path);
        let mode = self.get(path).ok_or(StatusCode::NoSuchFile)?.attributes(path).permissions.unwrap_or(0);
        let mut all = self.1.lock().unwrap();
        let mut meta = *all.get(path).unwrap_or(&Meta { mode: mode & 0o7777, ..DEFAULT });
        if meta.uid != DEFAULT.uid || attrs.uid.is_some_and(|uid| uid != meta.uid) {
            return Err(StatusCode::PermissionDenied);
        }
        meta.gid = attrs.gid.unwrap_or(meta.gid);
        meta.mode = attrs.permissions.map_or(meta.mode, |mode| mode & 0o7777);
        all.insert(path.clone(), meta);
        Ok(())
    }

    pub(crate) fn attributes(&self, path: &str, node: &Node) -> FileAttributes {
        let mut attrs = node.attributes(path);
        if let Some(meta) = self.1.lock().unwrap().get(path) {
            (attrs.uid, attrs.gid) = (Some(meta.uid), Some(meta.gid));
            attrs.permissions = attrs.permissions.map(|mode| mode & !0o7777 | meta.mode);
        }
        attrs
    }

    /// A folder with `count` items: one in every 50 is a folder, the rest are files.
    pub fn big_dir(&self, path: &str, count: usize) -> &Self {
        const EXTENSIONS: [&str; 6] = ["log", "jpg", "json", "html", "tar.gz", "php"];
        self.dir(path);
        for i in 0..count {
            if i % 50 == 0 {
                self.dir(&format!("{path}/folder-{i:05}"));
            } else {
                let ext = EXTENSIONS[i % EXTENSIONS.len()];
                let size = (i as u64).wrapping_mul(7919) % 9_000_000;
                self.generated(&format!("{path}/file-{i:05}-sample.{ext}"), size, i as u64);
            }
        }
        self
    }

    /// Lets tests check the result on the server directly.
    pub fn read_all(&self, path: &str) -> Option<Vec<u8>> {
        match self.get(path)? {
            Node::Dir | Node::Link(_) => None,
            Node::Bytes(bytes) => Some(bytes.lock().unwrap().clone()),
            Node::Generated { size, seed } => Some(generated(seed, 0, size as usize)),
        }
    }

    fn put(&self, path: &str, node: Node) -> &Self {
        let (parent, name) = split(path);
        self.0
            .lock()
            .unwrap()
            .get_mut(parent)
            .expect("no parent folder")
            .insert(name.to_owned(), node);
        self
    }

    pub(crate) fn get(&self, path: &str) -> Option<Node> {
        if path == "/" {
            return Some(Node::Dir);
        }
        let (parent, name) = split(path);
        self.0.lock().unwrap().get(parent)?.get(name).cloned()
    }

    /// Like [`Files::get`], but follows a link.
    pub(crate) fn target(&self, path: &str) -> Option<Node> {
        match self.get(path)? {
            Node::Link(target) => self.get(&target),
            node => Some(node),
        }
    }

    pub(crate) fn resolve(&self, path: &str) -> String {
        match self.get(path) {
            Some(Node::Link(target)) => target,
            _ => path.to_owned(),
        }
    }

    pub(crate) fn children(&self, path: &str) -> Option<Vec<(String, Node)>> {
        let path = match self.get(path) {
            Some(Node::Link(target)) => target,
            _ => path.to_owned(),
        };
        let dirs = self.0.lock().unwrap();
        Some(dirs.get(&path)?.iter().map(|(name, node)| (name.clone(), node.clone())).collect())
    }

    pub(crate) fn create(&self, path: &str) -> Result<Node, StatusCode> {
        let (parent, _) = split(path);
        if !self.0.lock().unwrap().contains_key(parent) {
            return Err(StatusCode::NoSuchFile);
        }
        self.bytes(path, Vec::new());
        self.get(path).ok_or(StatusCode::Failure)
    }

    pub(crate) fn make_dir(&self, path: &str) -> Result<(), StatusCode> {
        let (parent, _) = split(path);
        if self.get(path).is_some() {
            return Err(StatusCode::Failure);
        }
        if !self.0.lock().unwrap().contains_key(parent) {
            return Err(StatusCode::NoSuchFile);
        }
        self.dir(path);
        Ok(())
    }

    pub(crate) fn remove_file(&self, path: &str) -> Result<(), StatusCode> {
        match self.get(path) {
            None => Err(StatusCode::NoSuchFile),
            Some(Node::Dir) => Err(StatusCode::Failure),
            Some(_) => {
                let (parent, name) = split(path);
                self.0.lock().unwrap().get_mut(parent).and_then(|dir| dir.remove(name));
                self.1.lock().unwrap().remove(path);
                Ok(())
            }
        }
    }

    /// Like OpenSSH: a folder must be empty.
    pub(crate) fn remove_dir(&self, path: &str) -> Result<(), StatusCode> {
        let mut dirs = self.0.lock().unwrap();
        match dirs.get(path) {
            None => return Err(StatusCode::NoSuchFile),
            Some(children) if !children.is_empty() || path == "/" => {
                return Err(StatusCode::Failure);
            }
            Some(_) => {}
        }
        dirs.remove(path);
        let (parent, name) = split(path);
        dirs.get_mut(parent).and_then(|dir| dir.remove(name));
        self.1.lock().unwrap().remove(path);
        Ok(())
    }

    /// The `posix-rename@openssh.com` extension: replaces a file at the target.
    pub(crate) fn replace(&self, from: &str, to: &str) -> Result<(), StatusCode> {
        if self.get(from).is_none() {
            return Err(StatusCode::NoSuchFile);
        }
        match self.get(to) {
            Some(Node::Dir) => return Err(StatusCode::Failure),
            Some(_) => self.remove_file(to)?,
            None => {}
        }
        self.rename(from, to)
    }

    /// Like OpenSSH: returns a generic failure if the target exists.
    pub(crate) fn rename(&self, from: &str, to: &str) -> Result<(), StatusCode> {
        let node = self.get(from).ok_or(StatusCode::NoSuchFile)?;
        if self.get(to).is_some() || to.starts_with(&format!("{from}/")) {
            return Err(StatusCode::Failure);
        }
        let mut dirs = self.0.lock().unwrap();
        let (to_parent, to_name) = split(to);
        if !dirs.contains_key(to_parent) {
            return Err(StatusCode::NoSuchFile);
        }
        let (from_parent, from_name) = split(from);
        dirs.get_mut(from_parent).and_then(|dir| dir.remove(from_name));
        dirs.get_mut(to_parent).unwrap().insert(to_name.to_owned(), node);
        let mut meta = self.1.lock().unwrap();
        if let Some(moved) = meta.remove(from) {
            meta.insert(to.to_owned(), moved);
        }
        let prefix = format!("{from}/");
        let moved: Vec<String> =
            dirs.keys().filter(|key| *key == from || key.starts_with(&prefix)).cloned().collect();
        for key in moved {
            let children = dirs.remove(&key).unwrap();
            dirs.insert(format!("{to}{}", &key[from.len()..]), children);
        }
        Ok(())
    }
}

impl Node {
    pub fn attributes(&self, name: &str) -> FileAttributes {
        // A fixed date derived from the name, so that sorting and formatting can be tried in the
        // list.
        let hash = name.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
        let mut attrs = FileAttributes {
            size: Some(0),
            uid: Some(1000),
            user: Some("deploy".into()),
            gid: Some(33),
            group: Some("www-data".into()),
            permissions: Some(0o644),
            atime: Some(1_766_000_000),
            mtime: Some(1_766_000_000 - hash % 60_000_000),
        };
        match self {
            Node::Dir => {
                attrs.permissions = Some(0o755);
                attrs.size = Some(4096);
                attrs.set_type(FileMode::DIR);
            }
            Node::Link(target) => {
                attrs.size = Some(target.len() as u64);
                attrs.set_type(FileMode::LNK);
            }
            Node::Bytes(bytes) => {
                attrs.size = Some(bytes.lock().unwrap().len() as u64);
                attrs.set_type(FileMode::REG);
            }
            Node::Generated { size, .. } => {
                attrs.size = Some(*size);
                attrs.set_type(FileMode::REG);
            }
        }
        attrs
    }

    pub(crate) fn read(&self, offset: u64, len: u32) -> Result<Vec<u8>, StatusCode> {
        let slice = |size: u64| {
            if offset >= size { Err(StatusCode::Eof) } else { Ok((size - offset).min(len.into()) as usize) }
        };
        match self {
            Node::Dir | Node::Link(_) => Err(StatusCode::Failure),
            Node::Bytes(bytes) => {
                let bytes = bytes.lock().unwrap();
                let count = slice(bytes.len() as u64)?;
                Ok(bytes[offset as usize..][..count].to_vec())
            }
            Node::Generated { size, seed } => Ok(generated(*seed, offset, slice(*size)?)),
        }
    }
}
