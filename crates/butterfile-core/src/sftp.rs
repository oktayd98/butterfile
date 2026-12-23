use std::{
    collections::{HashSet, VecDeque},
    io::SeekFrom,
    path::{Path, PathBuf},
    sync::Arc,
};

use futures_util::{StreamExt, stream::FuturesOrdered};
use russh_sftp::{
    client::{Config, RawSftpSession, SftpSession, error::Error as SftpError, fs::File, rawsession::Limits},
    protocol::{File as RawEntry, FileAttributes, OpenFlags, StatusCode},
};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use crate::{Connection, Error, Result};

/// Number of READDIR requests sent back to back without waiting for replies. OpenSSH returns at
/// most 100 items per reply, so waiting for each one would cost 500 round trips for 50,000 files.
const READDIR_PIPELINE: usize = 32;
const COPY_BUFFER: usize = 256 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    Dir,
    File,
    Symlink,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
    /// Unix time in seconds.
    pub modified: Option<u32>,
    pub owner: Arc<str>,
    pub group: Arc<str>,
    /// Unix permissions (without the file type bits).
    pub mode: u32,
}

/// Result of [`Sftp::walk`]: path parts relative to the root folder, and the item.
#[derive(Debug, Clone)]
pub struct WalkItem {
    pub remote: String,
    pub relative: Vec<String>,
    pub entry: Entry,
}

pub fn join_remote(dir: &str, name: &str) -> String {
    if dir.is_empty() || dir.ends_with('/') { format!("{dir}{name}") } else { format!("{dir}/{name}") }
}

/// Uses two separate SFTP channels: the server handles the requests of one channel in order, so
/// browsing stays smooth during a large transfer only on a separate channel.
#[derive(Clone)]
pub struct Sftp {
    browse: Arc<RawSftpSession>,
    transfer: Arc<SftpSession>,
}

impl Sftp {
    pub(crate) async fn open(connection: &Connection) -> Result<Self> {
        let sftp = |e| Error::sftp("sftp", e);

        let mut browse = RawSftpSession::new(connection.sftp_channel().await?);
        let version = browse.init().await.map_err(sftp)?;
        if version.extensions.get("limits@openssh.com").is_some_and(|v| v == "1") {
            let limits = Limits::from(browse.limits().await.map_err(sftp)?);
            browse.set_limits(limits);
        }

        // The default of 16 requests clearly lowers speed on high-latency links: at a 50 ms round
        // trip, downloads measured 109 MB/s with 64 requests instead of 58.
        let config = Config { max_concurrent_reads: 64, max_concurrent_writes: 64, ..Config::default() };
        let transfer = SftpSession::new_with_config(connection.sftp_channel().await?, config)
            .await
            .map_err(sftp)?;
        Ok(Self { browse: Arc::new(browse), transfer: Arc::new(transfer) })
    }

    pub async fn list(&self, path: &str) -> Result<Vec<Entry>> {
        let mut entries = Vec::new();
        self.list_with(path, |batch| entries.extend(batch)).await?;
        Ok(entries)
    }

    /// While reading a folder, reports each reply through `on_batch` as it arrives, so the UI can
    /// show the first rows without waiting for all of a large folder.
    pub async fn list_with(&self, path: &str, mut on_batch: impl FnMut(Vec<Entry>)) -> Result<()> {
        let handle = self.browse.opendir(path).await.map_err(|e| Error::sftp(path, e))?.handle;
        let mut names = Interner::default();
        let mut requests = FuturesOrdered::new();
        let mut result = Ok(());

        // The first request goes alone, so that small folders cause no extra requests.
        requests.push_back(self.browse.readdir(handle.clone()));
        while let Some(reply) = requests.next().await {
            match reply {
                Ok(reply) => {
                    on_batch(reply.files.into_iter().filter_map(|f| entry(f, &mut names)).collect());
                    while requests.len() < READDIR_PIPELINE {
                        requests.push_back(self.browse.readdir(handle.clone()));
                    }
                }
                Err(SftpError::Status(s)) if s.status_code == StatusCode::Eof => break,
                Err(error) => {
                    result = Err(Error::sftp(path, error));
                    break;
                }
            }
        }
        // The remaining requests will get EOF too; there is no need to wait for their replies.
        drop(requests);
        let _ = self.browse.close(handle).await;
        result
    }

    pub async fn stat(&self, path: &str) -> Result<Entry> {
        let attrs = self.browse.stat(path).await.map_err(|e| Error::sftp(path, e))?.attrs;
        let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or(path).to_owned();
        Ok(from_attrs(name, &attrs, "".into(), "".into()))
    }

    pub async fn exists(&self, path: &str) -> Result<bool> {
        match self.stat(path).await {
            Ok(_) => Ok(true),
            Err(Error::NotFound(_)) => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// Turns a relative path into a full one; `.` is the home folder of the logged-in account.
    pub async fn canonicalize(&self, path: &str) -> Result<String> {
        let reply = self.browse.realpath(path).await.map_err(|e| Error::sftp(path, e))?;
        let first = reply.files.first().ok_or_else(|| Error::NotFound(path.into()))?;
        Ok(first.filename.to_string_lossy().into_owned())
    }

    pub async fn create_dir(&self, path: &str) -> Result<()> {
        self.browse
            .mkdir(path, FileAttributes::empty())
            .await
            .map(drop)
            .map_err(|e| Error::sftp(path, e))
    }

    /// Moves within the server. Does not overwrite an existing target.
    pub async fn rename(&self, from: &str, to: &str) -> Result<()> {
        if self.exists(to).await? {
            return Err(Error::AlreadyExists(to.into()));
        }
        self.browse.rename(from, to).await.map(drop).map_err(|e| Error::sftp(from, e))
    }

    pub async fn remove_file(&self, path: &str) -> Result<()> {
        self.browse.remove(path).await.map(drop).map_err(|e| Error::sftp(path, e))
    }

    /// Opens a file for reading in pieces. Read-ahead happens inside `russh-sftp`.
    pub async fn open_read(&self, path: &str) -> Result<RemoteFile> {
        let file = self.transfer.open(path).await.map_err(|e| Error::sftp(path, e))?;
        Ok(RemoteFile { file })
    }

    /// Returns everything under `root`, parent folders first. Symbolic links are not followed.
    pub async fn walk(&self, root: &str) -> Result<Vec<WalkItem>> {
        let mut found = Vec::new();
        let mut queue = VecDeque::from([(root.to_owned(), Vec::<String>::new())]);
        while let Some((dir, prefix)) = queue.pop_front() {
            for entry in self.list(&dir).await? {
                let remote = join_remote(&dir, &entry.name);
                let mut relative = prefix.clone();
                relative.push(entry.name.clone());
                if entry.kind == EntryKind::Dir {
                    queue.push_back((remote.clone(), relative.clone()));
                }
                found.push(WalkItem { remote, relative, entry });
            }
        }
        Ok(found)
    }

    /// `progress` is called with the total number of bytes transferred so far.
    pub async fn upload(
        &self,
        local: &Path,
        remote: &str,
        overwrite: bool,
        mut progress: impl FnMut(u64),
    ) -> Result<u64> {
        let mut source = tokio::fs::File::open(local).await?;
        let mode = if overwrite { OpenFlags::TRUNCATE } else { OpenFlags::EXCLUDE };
        let mut target = match self
            .transfer
            .open_with_flags(remote, OpenFlags::WRITE | OpenFlags::CREATE | mode)
            .await
        {
            Ok(file) => file,
            // SFTP v3 has no "already exists" code; the server returns a generic failure.
            Err(_) if !overwrite && self.exists(remote).await? => {
                return Err(Error::AlreadyExists(remote.into()));
            }
            Err(error) => return Err(Error::sftp(remote, error)),
        };

        let copied = async {
            let mut buffer = vec![0; COPY_BUFFER];
            let mut total = 0;
            loop {
                let read = source.read(&mut buffer).await?;
                if read == 0 {
                    break;
                }
                target.write_all(&buffer[..read]).await?;
                total += read as u64;
                progress(total);
            }
            target.close().await?;
            Ok(total)
        }
        .await;

        if copied.is_err() && !overwrite {
            // The partial file was created by this call; it must not look complete.
            let _ = self.remove_file(remote).await;
        }
        copied
    }

    /// Writes to `*.butterfile-part` first and renames it to the real name when done.
    pub async fn download(
        &self,
        remote: &str,
        local: &Path,
        overwrite: bool,
        mut progress: impl FnMut(u64),
    ) -> Result<u64> {
        let taken = || Error::AlreadyExists(local.display().to_string());
        if !overwrite && tokio::fs::try_exists(local).await? {
            return Err(taken());
        }
        let mut source = self.open_read(remote).await?;
        let part = part_path(local);

        let copied: Result<u64> = async {
            let mut target = tokio::fs::File::create(&part).await?;
            let mut buffer = vec![0; COPY_BUFFER];
            let mut total = 0;
            loop {
                let read = source.read(&mut buffer).await?;
                if read == 0 {
                    break;
                }
                target.write_all(&buffer[..read]).await?;
                total += read as u64;
                progress(total);
            }
            target.flush().await?;
            drop(target);
            if !overwrite && tokio::fs::try_exists(local).await? {
                return Err(taken());
            }
            tokio::fs::rename(&part, local).await?;
            Ok(total)
        }
        .await;

        if copied.is_err() {
            let _ = tokio::fs::remove_file(&part).await;
        }
        copied
    }
}

/// Where [`Sftp::download`] keeps the file until it is complete.
pub(crate) fn part_path(local: &Path) -> PathBuf {
    let mut name = local.as_os_str().to_owned();
    name.push(".butterfile-part");
    name.into()
}

pub struct RemoteFile {
    file: File,
}

impl RemoteFile {
    /// Fills the buffer as far as possible; returns 0 only at the end of the file.
    pub async fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        let mut filled = 0;
        while filled < buffer.len() {
            match self.file.read(&mut buffer[filled..]).await? {
                0 => break,
                n => filled += n,
            }
        }
        Ok(filled)
    }

    pub async fn seek(&mut self, position: u64) -> Result<()> {
        self.file.seek(SeekFrom::Start(position)).await?;
        Ok(())
    }
}

/// Owner and group names repeat over thousands of rows; a single copy is kept.
#[derive(Default)]
struct Interner(HashSet<Arc<str>>);

impl Interner {
    fn get(&mut self, text: &str) -> Arc<str> {
        if let Some(found) = self.0.get(text) {
            return found.clone();
        }
        let text: Arc<str> = text.into();
        self.0.insert(text.clone());
        text
    }
}

fn entry(raw: RawEntry, names: &mut Interner) -> Option<Entry> {
    let name = raw.filename.to_string_lossy().into_owned();
    // The name is untrusted input; one with a separator in it could point to another folder.
    if name.is_empty() || name == "." || name == ".." || name.contains('/') {
        return None;
    }
    // SFTP v3 attributes carry only numeric ids. The names are in the `longname` field, which looks
    // like `ls -l`: permissions, link count, owner, group, size...
    let mut columns = raw.longname.split_whitespace().skip(2);
    let mut column = |id: Option<u32>| match columns.next() {
        Some(text) => names.get(text),
        None => names.get(&id.map(|id| id.to_string()).unwrap_or_default()),
    };
    let owner = column(raw.attrs.uid);
    let group = column(raw.attrs.gid);
    Some(from_attrs(name, &raw.attrs, owner, group))
}

fn from_attrs(name: String, attrs: &FileAttributes, owner: Arc<str>, group: Arc<str>) -> Entry {
    let kind = match attrs.file_type() {
        t if t.is_dir() => EntryKind::Dir,
        t if t.is_symlink() => EntryKind::Symlink,
        t if t.is_file() => EntryKind::File,
        _ => EntryKind::Other,
    };
    Entry {
        name,
        kind,
        size: attrs.size.unwrap_or(0),
        modified: attrs.mtime,
        owner,
        group,
        mode: attrs.permissions.unwrap_or(0) & 0o7777,
    }
}
