//! What the rest of the app needs from a place with files, whether that is a server or S3.

use std::path::{Path, PathBuf};

use futures_util::{Stream, StreamExt, stream};
use tokio::io::AsyncWriteExt;

use crate::{
    Entry, EntryKind, Error, Result, S3, Sftp, SftpFile, WalkItem,
    s3::S3File,
};

const FOLDERS_AT_ONCE: usize = 8;
const COPY_BUFFER: usize = 256 * 1024;

pub(crate) enum UploadStep {
    /// Writing begins. Names what [`Storage::remove_part`] has to remove if the upload is dropped.
    Started(Option<String>),
    /// This many bytes were sent.
    Sent(u64),
    /// Everything was sent; the file is about to get its real name.
    Finishing,
}

#[derive(Clone)]
pub enum Storage {
    Sftp(Sftp),
    S3(S3),
}

impl From<Sftp> for Storage {
    fn from(sftp: Sftp) -> Self {
        Self::Sftp(sftp)
    }
}

impl From<S3> for Storage {
    fn from(s3: S3) -> Self {
        Self::S3(s3)
    }
}

impl Storage {
    pub async fn list(&self, path: &str) -> Result<Vec<Entry>> {
        match self {
            Self::Sftp(sftp) => sftp.list(path).await,
            Self::S3(s3) => s3.list(path).await,
        }
    }

    /// Lists several folders at the same time; the results come in the order of `dirs`.
    pub(crate) fn list_all(&self, dirs: Vec<String>) -> impl Stream<Item = Result<Vec<Entry>>> + Send {
        let storage = self.clone();
        let list = move |dir: String| {
            let storage = storage.clone();
            async move { storage.list(&dir).await }
        };
        stream::iter(dirs).map(list).buffered(FOLDERS_AT_ONCE)
    }

    /// Follows links.
    pub async fn stat(&self, path: &str) -> Result<Entry> {
        match self {
            Self::Sftp(sftp) => sftp.stat(path).await,
            Self::S3(s3) => s3.stat(path).await,
        }
    }

    /// Does not follow links.
    pub async fn kind(&self, path: &str) -> Result<EntryKind> {
        match self {
            Self::Sftp(sftp) => sftp.kind(path).await,
            Self::S3(s3) => Ok(s3.stat(path).await?.kind),
        }
    }

    pub async fn create_dir(&self, path: &str) -> Result<()> {
        match self {
            Self::Sftp(sftp) => sftp.create_dir(path).await,
            Self::S3(s3) => s3.create_dir(path).await,
        }
    }

    pub async fn create_file(&self, path: &str) -> Result<()> {
        match self {
            Self::Sftp(sftp) => sftp.create_file(path).await,
            Self::S3(s3) => s3.create_file(path).await,
        }
    }

    pub async fn modes(&self, paths: &[String]) -> Result<Vec<u32>> {
        match self {
            Self::Sftp(sftp) => sftp.modes(paths).await,
            Self::S3(_) => Err(NO_MODES),
        }
    }

    pub async fn change_modes(&self, paths: &[String], set: u32, clear: u32) -> (usize, Option<Error>) {
        match self {
            Self::Sftp(sftp) => sftp.change_modes(paths, set, clear).await,
            Self::S3(_) => (0, Some(NO_MODES)),
        }
    }

    /// Moves within the server. Does not overwrite an existing target.
    pub async fn rename(&self, from: &str, to: &str) -> Result<()> {
        match self {
            Self::Sftp(sftp) => sftp.rename(from, to).await,
            Self::S3(s3) => s3.rename(from, to, false).await,
        }
    }

    /// Moves a file within the server, replacing the file at `to`.
    pub async fn replace(&self, from: &str, to: &str) -> Result<()> {
        match self {
            Self::Sftp(sftp) => sftp.replace(from, to).await,
            Self::S3(s3) => s3.rename(from, to, true).await,
        }
    }

    /// Deletes files, and folders with everything in them. `progress` gets the number of deleted
    /// items and the total. Dropping the future stops the work.
    pub async fn remove(&self, paths: &[String], progress: impl FnMut(u64, u64)) -> Result<()> {
        match self {
            Self::Sftp(sftp) => sftp.remove(paths, progress).await,
            Self::S3(s3) => s3.remove(paths, progress).await,
        }
    }

    /// Everything under `root`, parent folders first.
    pub async fn walk(&self, root: &str) -> Result<Vec<WalkItem>> {
        match self {
            Self::Sftp(sftp) => sftp.walk(root).await,
            Self::S3(s3) => s3.walk(root).await,
        }
    }

    pub async fn open_read(&self, path: &str) -> Result<RemoteFile> {
        Ok(RemoteFile(match self {
            Self::Sftp(sftp) => Source::Sftp(Box::new(sftp.open_read(path).await?)),
            Self::S3(s3) => Source::S3(Box::new(s3.open_read(path).await?)),
        }))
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

    /// Replaces the content of a file, or creates it.
    pub async fn write(&self, path: &str, content: &[u8]) -> Result<()> {
        match self {
            Self::Sftp(sftp) => sftp.write(path, content).await,
            Self::S3(s3) => s3.write(path, content).await,
        }
    }

    pub(crate) async fn upload(
        &self,
        local: &Path,
        remote: &str,
        overwrite: bool,
        on_step: impl FnMut(UploadStep),
    ) -> Result<u64> {
        match self {
            Self::Sftp(sftp) => sftp.upload_steps(local, remote, overwrite, on_step).await,
            Self::S3(s3) => s3.upload(local, remote, overwrite, on_step).await,
        }
    }

    /// Removes what an upload left behind.
    pub(crate) async fn remove_part(&self, part: &str) -> Result<()> {
        match self {
            Self::Sftp(sftp) => sftp.remove_file(part).await,
            Self::S3(s3) => s3.remove_part(part).await,
        }
    }

    /// `progress` gets the total number of bytes so far. Writes to `*.butterfile-part` first and
    /// renames it to the real name when done.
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

const NO_MODES: Error = Error::Unsupported("files on S3 have no permissions of this kind");

/// Where [`Storage::download`] keeps the file until it is complete.
pub(crate) fn part_path(local: &Path) -> PathBuf {
    let mut name = local.as_os_str().to_owned();
    name.push(".butterfile-part");
    name.into()
}

/// A remote file that is being read in pieces.
pub struct RemoteFile(Source);

enum Source {
    Sftp(Box<SftpFile>),
    S3(Box<S3File>),
}

impl RemoteFile {
    /// Fills the buffer as far as possible; returns 0 only at the end of the file.
    pub async fn read(&mut self, buffer: &mut [u8]) -> Result<usize> {
        match &mut self.0 {
            Source::Sftp(file) => file.read(buffer).await,
            Source::S3(file) => file.read(buffer).await,
        }
    }

    pub async fn seek(&mut self, position: u64) -> Result<()> {
        match &mut self.0 {
            Source::Sftp(file) => file.seek(position).await,
            Source::S3(file) => {
                file.seek(position);
                Ok(())
            }
        }
    }
}
