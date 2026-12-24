use std::{
    cmp::Reverse,
    collections::HashSet,
    io::SeekFrom,
    path::{Path, PathBuf},
    pin::pin,
    sync::Arc,
};

use futures_util::{
    Stream, StreamExt, TryStreamExt,
    stream::{self, FuturesOrdered},
};
use russh_sftp::{
    client::{Config, RawSftpSession, SftpSession, error::Error as SftpError, fs::File, rawsession::Limits},
    protocol::{File as RawEntry, FileAttributes, OpenFlags, StatusCode},
};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};

use crate::{Connection, Error, Result, new_id};

/// Number of READDIR requests sent back to back without waiting for replies. OpenSSH returns at
/// most 100 items per reply, so waiting for each one would cost 500 round trips for 50,000 files.
const READDIR_PIPELINE: usize = 32;
/// Number of delete requests sent without waiting for replies.
const REMOVE_PIPELINE: usize = 32;
/// Number of files whose permissions are read or changed at the same time.
const MODE_PIPELINE: usize = 32;
const FOLDERS_AT_ONCE: usize = 8;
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

/// Path of `name` inside `dir`. Refuses names that would point anywhere else, such as `..`.
pub fn child_path(dir: &str, name: &str) -> Result<String> {
    if name.trim().is_empty() || name == "." || name == ".." || name.contains(['/', '\0']) {
        return Err(Error::InvalidName(name.into()));
    }
    Ok(join_remote(dir, name))
}

/// The full path that a user means by `typed` while the folder `open` is on screen. `~` is `home`.
/// Like `cd` in a shell, `..` goes back in the path as it is written, even through a link.
pub fn typed_path(typed: &str, open: &str, home: &str) -> String {
    let typed = typed.trim();
    let (start, rest) = match typed.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => (home, rest),
        _ if typed.starts_with('/') => ("", typed),
        _ => (open, typed),
    };
    let mut parts = Vec::new();
    for part in start.split('/').chain(rest.split('/')) {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    format!("/{}", parts.join("/"))
}

/// Uses two separate SFTP channels: the server handles the requests of one channel in order, so
/// browsing stays smooth during a large transfer only on a separate channel.
#[derive(Clone)]
pub struct Sftp {
    browse: Arc<RawSftpSession>,
    transfer: Arc<SftpSession>,
    /// The server can replace a file in one step.
    posix_rename: bool,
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

        let posix_rename = version.extensions.get("posix-rename@openssh.com").is_some_and(|v| v == "1");

        // The default of 16 requests clearly lowers speed on high-latency links: at a 50 ms round
        // trip, downloads measured 109 MB/s with 64 requests instead of 58.
        let config = Config { max_concurrent_reads: 64, max_concurrent_writes: 64, ..Config::default() };
        let transfer = SftpSession::new_with_config(connection.sftp_channel().await?, config)
            .await
            .map_err(sftp)?;
        Ok(Self { browse: Arc::new(browse), transfer: Arc::new(transfer), posix_rename })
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
        match self.browse.mkdir(path, FileAttributes::empty()).await {
            Ok(_) => Ok(()),
            // SFTP v3 has no "already exists" code; the server returns a generic failure.
            Err(SftpError::Status(s)) if s.status_code == StatusCode::Failure && self.exists(path).await? => {
                Err(Error::AlreadyExists(path.into()))
            }
            Err(error) => Err(Error::sftp(path, error)),
        }
    }

    /// Creates an empty file. Never touches one that exists.
    pub async fn create_file(&self, path: &str) -> Result<()> {
        let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::EXCLUDE;
        match self.browse.open(path, flags, FileAttributes::empty()).await {
            Ok(file) => self.browse.close(file.handle).await.map(drop).map_err(|e| Error::sftp(path, e)),
            // A link that leads nowhere takes the name too, so links are not followed here.
            Err(SftpError::Status(s))
                if s.status_code == StatusCode::Failure && self.kind(path).await.is_ok() =>
            {
                Err(Error::AlreadyExists(path.into()))
            }
            Err(error) => Err(Error::sftp(path, error)),
        }
    }

    /// Permissions of each path, as in [`Entry::mode`]. For a link, those of what it leads to.
    pub async fn modes(&self, paths: &[String]) -> Result<Vec<u32>> {
        let mode = |path: String| async move { Ok(self.stat(&path).await?.mode) };
        stream::iter(paths.to_vec()).map(mode).buffered(MODE_PIPELINE).try_collect().await
    }

    /// Turns the permission bits in `set` on and those in `clear` off; the others stay as they are.
    /// Goes on after an error, and returns how many paths were changed and the first error.
    pub async fn change_modes(&self, paths: &[String], set: u32, clear: u32) -> (usize, Option<Error>) {
        let change = |path: String| async move {
            let old = self.stat(&path).await?.mode;
            let mode = (old & !clear | set) & 0o7777;
            if mode == old {
                return Ok(());
            }
            let attrs = FileAttributes { permissions: Some(mode), ..FileAttributes::empty() };
            self.browse.setstat(path.as_str(), attrs).await.map(drop).map_err(|e| Error::sftp(&path, e))
        };
        let results: Vec<Result<()>> =
            stream::iter(paths.to_vec()).map(change).buffered(MODE_PIPELINE).collect().await;
        let changed = results.iter().filter(|result| result.is_ok()).count();
        (changed, results.into_iter().find_map(Result::err))
    }

    /// Moves within the server. Does not overwrite an existing target.
    pub async fn rename(&self, from: &str, to: &str) -> Result<()> {
        if self.exists(to).await? {
            return Err(Error::AlreadyExists(to.into()));
        }
        self.browse.rename(from, to).await.map(drop).map_err(|e| Error::sftp(from, e))
    }

    /// Does not follow links.
    pub async fn kind(&self, path: &str) -> Result<EntryKind> {
        let attrs = self.browse.lstat(path).await.map_err(|e| Error::sftp(path, e))?.attrs;
        Ok(from_attrs(String::new(), &attrs, "".into(), "".into()).kind)
    }

    /// Moves a file within the server, replacing the file at `to`. Folders are never replaced, and
    /// a folder never replaces a file. If it fails, the old file is still there.
    pub async fn replace(&self, from: &str, to: &str) -> Result<()> {
        match self.kind(to).await {
            Err(Error::NotFound(_)) => return self.rename(from, to).await,
            Err(error) => return Err(error),
            Ok(EntryKind::Dir) => return Err(Error::AlreadyExists(to.into())),
            Ok(_) if self.kind(from).await? == EntryKind::Dir => {
                return Err(Error::AlreadyExists(to.into()));
            }
            Ok(_) => {}
        }
        if self.posix_rename {
            return self.browse.posix_rename(from, to).await.map(drop).map_err(|e| Error::sftp(from, e));
        }
        // Without that extension the old file is set aside until the new one is in place.
        let aside = format!("{to}.butterfile-old");
        self.rename(to, &aside).await?;
        if let Err(error) = self.rename(from, to).await {
            let _ = self.rename(&aside, to).await;
            return Err(error);
        }
        self.remove_file(&aside).await
    }

    pub async fn remove_file(&self, path: &str) -> Result<()> {
        self.browse.remove(path).await.map(drop).map_err(|e| Error::sftp(path, e))
    }

    /// Deletes files, and folders with everything in them. Links are deleted, never followed. All
    /// folders are read first, so nothing is deleted if one of them cannot be read. `progress` gets
    /// the number of deleted items and the total. Dropping the future stops the work.
    pub async fn remove(&self, paths: &[String], mut progress: impl FnMut(u64, u64)) -> Result<()> {
        let mut files = Vec::new();
        let mut dirs = Vec::new();
        for path in paths {
            let attrs = self.browse.lstat(path.as_str()).await.map_err(|e| Error::sftp(path, e))?.attrs;
            if !attrs.file_type().is_dir() {
                files.push(path.clone());
                continue;
            }
            dirs.push((0, path.clone()));
            for item in self.walk(path).await? {
                match item.entry.kind {
                    EntryKind::Dir => dirs.push((item.relative.len(), item.remote)),
                    _ => files.push(item.remote),
                }
            }
        }

        let (mut done, total) = (0, (files.len() + dirs.len()) as u64);
        progress(done, total);
        // A folder must be empty before it can be deleted: files first, then the deepest folders.
        dirs.sort_by_key(|(depth, _)| Reverse(*depth));
        let levels = dirs.chunk_by(|a, b| a.0 == b.0).map(|level| level.iter().map(|d| d.1.clone()).collect());
        let steps: Vec<(bool, Vec<String>)> =
            std::iter::once((false, files)).chain(levels.map(|level| (true, level))).collect();
        for (is_dir, paths) in steps {
            let mut replies = stream::iter(paths)
                .map(|path| {
                    let browse = self.browse.clone();
                    async move {
                        let reply =
                            if is_dir { browse.rmdir(path.as_str()).await } else { browse.remove(path.as_str()).await };
                        reply.map_err(|e| Error::sftp(&path, e))
                    }
                })
                .buffer_unordered(REMOVE_PIPELINE);
            while let Some(reply) = replies.next().await {
                reply?;
                done += 1;
                progress(done, total);
            }
        }
        Ok(())
    }

    /// Opens a file for reading in pieces. Read-ahead happens inside `russh-sftp`.
    pub async fn open_read(&self, path: &str) -> Result<RemoteFile> {
        let file = self.transfer.open(path).await.map_err(|e| Error::sftp(path, e))?;
        Ok(RemoteFile { file })
    }

    /// The whole content of a file of at most `limit` bytes. The size the server reports is not
    /// trusted: files under `/proc` report 0.
    pub async fn read(&self, path: &str, limit: u64) -> Result<Vec<u8>> {
        let mut file = self.open_read(path).await?;
        let mut content = Vec::new();
        let mut buffer = vec![0; COPY_BUFFER];
        loop {
            match file.read(&mut buffer).await? {
                0 => return Ok(content),
                read => content.extend_from_slice(&buffer[..read]),
            }
            if content.len() as u64 > limit {
                return Err(Error::TooLarge(limit / (1024 * 1024)));
            }
        }
    }

    /// Replaces the content of a file, or creates it. The file itself stays the same, so its owner,
    /// permissions and links are kept; if this fails, the file may be incomplete.
    pub async fn write(&self, path: &str, content: &[u8]) -> Result<()> {
        let flags = OpenFlags::WRITE | OpenFlags::CREATE | OpenFlags::TRUNCATE;
        let mut file = self.transfer.open_with_flags(path, flags).await.map_err(|e| Error::sftp(path, e))?;
        file.write_all(content).await?;
        file.close().await?;
        Ok(())
    }

    /// Returns everything under `root`, parent folders first. Symbolic links are not followed.
    pub async fn walk(&self, root: &str) -> Result<Vec<WalkItem>> {
        let mut found = Vec::new();
        let mut level = vec![(root.to_owned(), Vec::<String>::new())];
        while !level.is_empty() {
            let dirs = level.iter().map(|(dir, _)| dir.clone()).collect();
            let mut lists = pin!(self.list_all(dirs));
            let mut next = Vec::new();
            for (dir, prefix) in &level {
                for entry in lists.next().await.expect("one list for each folder")? {
                    let remote = join_remote(dir, &entry.name);
                    let mut relative = prefix.clone();
                    relative.push(entry.name.clone());
                    if entry.kind == EntryKind::Dir {
                        next.push((remote.clone(), relative.clone()));
                    }
                    found.push(WalkItem { remote, relative, entry });
                }
            }
            level = next;
        }
        Ok(found)
    }

    /// Lists several folders at the same time; the results come in the order of `dirs`.
    pub(crate) fn list_all(&self, dirs: Vec<String>) -> impl Stream<Item = Result<Vec<Entry>>> + Send {
        let sftp = self.clone();
        let list = move |dir: String| {
            let sftp = sftp.clone();
            async move { sftp.list(&dir).await }
        };
        stream::iter(dirs).map(list).buffered(FOLDERS_AT_ONCE)
    }

    /// Sends a file. `progress` is called with the total number of bytes transferred so far.
    pub async fn upload(
        &self,
        local: &Path,
        remote: &str,
        overwrite: bool,
        mut progress: impl FnMut(u64),
    ) -> Result<u64> {
        let on_step = |step| {
            if let UploadStep::Sent(bytes) = step {
                progress(bytes);
            }
        };
        self.upload_through(local, remote, &remote_part(remote), overwrite, on_step).await
    }

    /// Writes to `part`, a new file next to `remote`, and gives it the real name when it is complete.
    /// Until then a file that is being overwritten stays as it was.
    pub(crate) async fn upload_through(
        &self,
        local: &Path,
        remote: &str,
        part: &str,
        overwrite: bool,
        mut on_step: impl FnMut(UploadStep),
    ) -> Result<u64> {
        let mut source = tokio::fs::File::open(local).await?;
        let (mut target, place) = self.open_target(remote, part, overwrite).await?;
        on_step(UploadStep::Sent(0));

        let sent = async {
            let mut buffer = vec![0; COPY_BUFFER];
            let mut total = 0;
            loop {
                let read = source.read(&mut buffer).await?;
                if read == 0 {
                    break;
                }
                target.write_all(&buffer[..read]).await?;
                total += read as u64;
                on_step(UploadStep::Sent(total));
            }
            // Asked while the file is being closed, which saves small files a round trip.
            let new = matches!(place, Place::New);
            let (closed, taken) =
                tokio::join!(target.close(), async { if new { self.exists(remote).await } else { Ok(false) } });
            closed?;
            if taken? {
                return Err(Error::AlreadyExists(remote.into()));
            }
            on_step(UploadStep::Finishing);
            match &place {
                Place::New => self
                    .browse
                    .rename(part, remote)
                    .await
                    .map(drop)
                    .map_err(|error| match error {
                        SftpError::Status(_) => Error::Unfinished(remote.into()),
                        other => Error::sftp(remote, other),
                    })?,
                Place::Instead(real) => self.replace(part, real).await?,
                Place::Direct => {}
            }
            Ok(total)
        }
        .await;

        if sent.is_err() && !matches!(place, Place::Direct) {
            let _ = self.remove_file(part).await;
        }
        sent
    }

    async fn open_target(&self, remote: &str, part: &str, overwrite: bool) -> Result<(File, Place)> {
        let failed = |error| Error::sftp(remote, error);
        let old = if overwrite { self.real_file(remote).await? } else { None };
        let Some((real, old)) = old else {
            return Ok((self.create(part, OpenFlags::EXCLUDE).await.map_err(failed)?, Place::New));
        };
        // Some servers do not say where a link leads.
        if old.file_type().is_symlink() {
            return Ok((self.create(&real, OpenFlags::TRUNCATE).await.map_err(failed)?, Place::Direct));
        }
        // The new file takes the place of the old one only if it can be like it. Otherwise the
        // content is written into the old file: a web server may lose access to a file that
        // changes its owner.
        match self.create(part, OpenFlags::EXCLUDE).await.map_err(failed) {
            Ok(file) => {
                if self.make_alike(part, &old).await {
                    return Ok((file, Place::Instead(real)));
                }
                drop(file.close().await);
                self.remove_file(part).await?;
            }
            // The account may change the file but not add one to the folder.
            Err(Error::PermissionDenied(_)) => {}
            Err(error) => return Err(error),
        }
        Ok((self.create(&real, OpenFlags::TRUNCATE).await.map_err(failed)?, Place::Direct))
    }

    async fn create(&self, path: &str, mode: OpenFlags) -> std::result::Result<File, SftpError> {
        self.transfer.open_with_flags(path, OpenFlags::WRITE | OpenFlags::CREATE | mode).await
    }

    /// The file at `path`, or the one that a link there leads to; `None` if there is none.
    async fn real_file(&self, path: &str) -> Result<Option<(String, FileAttributes)>> {
        let mut real = path.to_owned();
        let attrs = match self.browse.lstat(path).await.map_err(|e| Error::sftp(path, e)) {
            Ok(found) if found.attrs.file_type().is_symlink() => {
                real = self.canonicalize(path).await?;
                self.browse.lstat(real.as_str()).await.map_err(|e| Error::sftp(path, e))?.attrs
            }
            Ok(found) => found.attrs,
            Err(Error::NotFound(_)) => return Ok(None),
            Err(error) => return Err(error),
        };
        if attrs.file_type().is_dir() {
            return Err(Error::AlreadyExists(path.into()));
        }
        Ok(Some((real, attrs)))
    }

    /// Gives the file at `path` the group and permissions of `old`. Returns `false` if that is not
    /// possible, or if the owner differs, which only the administrator could change.
    async fn make_alike(&self, path: &str, old: &FileAttributes) -> bool {
        let Ok(new) = self.browse.stat(path).await else {
            return false;
        };
        let new = new.attrs;
        if old.uid != new.uid {
            return false;
        }
        let mode = |attrs: &FileAttributes| attrs.permissions.map(|mode| mode & 0o7777);
        let mut change = FileAttributes::empty();
        if old.gid != new.gid {
            (change.uid, change.gid) = (old.uid, old.gid);
        }
        // Changing the group can take permissions away, so they are set in both cases.
        if mode(old) != mode(&new) || change.gid.is_some() {
            change.permissions = mode(old);
        }
        if change.gid.is_none() && change.permissions.is_none() {
            return true;
        }
        self.browse.setstat(path, change).await.is_ok()
    }

    /// `progress` is as in [`Sftp::upload`]. Writes to `*.butterfile-part` first and renames it to the real name when done.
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
            progress(0);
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

/// A new name next to `remote` for a file that is being sent. Two uploads never share one.
pub(crate) fn remote_part(remote: &str) -> String {
    let (folder, name) = remote.rsplit_once('/').map_or(("", remote), |(folder, name)| (folder, name));
    // Names on a server may be at most 255 bytes long.
    let mut end = name.len().min(220);
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    let slash = if remote.contains('/') { "/" } else { "" };
    format!("{folder}{slash}{}.{}.butterfile-part", &name[..end], &new_id()[8..])
}

pub(crate) enum UploadStep {
    /// This many bytes were sent. The first one, with 0, means that the part exists.
    Sent(u64),
    /// Everything was sent; the file is about to get its real name.
    Finishing,
}

/// What becomes of the part of an upload.
enum Place {
    New,
    /// Replaces the file with this path.
    Instead(String),
    /// There is no part; the old file is written directly.
    Direct,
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
