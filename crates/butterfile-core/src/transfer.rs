use std::{
    collections::{HashMap, HashSet},
    future::Future,
    path::{Path, PathBuf},
    pin::pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use serde::Serialize;
use tokio::sync::{Semaphore, watch};

use crate::{Entry, EntryKind, Error, Result, Sftp, join_remote, sftp::part_path};

/// Number of jobs that run at the same time. The rest wait in the queue.
const PARALLEL: usize = 2;
const REPORT_EVERY: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TransferState {
    Waiting,
    Running,
    Paused,
    /// The target has a file with the same name; nothing was written, waiting for the user's
    /// decision.
    Conflict,
    Failed,
    Cancelled,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    Upload,
    Download,
}

/// A job as the UI sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub id: u64,
    pub direction: Direction,
    pub server: String,
    pub name: String,
    /// The target folder: on the server for an upload, on this computer for a download.
    pub to: String,
    pub state: TransferState,
    pub done: u64,
    pub total: u64,
    pub files_done: usize,
    pub files_total: usize,
    pub message: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Run,
    Pause,
    Cancel,
}

/// What a retry needs to continue where the job stopped.
#[derive(Default)]
struct Resume {
    /// Remote paths of the finished files.
    finished: HashSet<String>,
    /// The file this job created but could not finish.
    partial: Option<Partial>,
    overwrite: bool,
}

#[derive(Clone, PartialEq, Eq)]
enum Partial {
    Remote(String),
    Local(PathBuf),
}

enum Work {
    Upload { sources: Vec<PathBuf>, to: String },
    Download { sources: Vec<String>, to: PathBuf },
}

struct Job {
    work: Work,
    view: Mutex<Transfer>,
    control: watch::Sender<Control>,
    resume: Mutex<Resume>,
}

type Notify = Box<dyn Fn(&Transfer) + Send + Sync>;

struct Inner {
    next: AtomicU64,
    jobs: Mutex<HashMap<u64, Arc<Job>>>,
    slots: Semaphore,
    notify: Notify,
}

/// The queue of uploads and downloads. Must be used from within a Tokio runtime.
#[derive(Clone)]
pub struct Transfers(Arc<Inner>);

impl Transfers {
    /// `notify` is called on every state change, and at most ten times a second while running.
    pub fn new(notify: impl Fn(&Transfer) + Send + Sync + 'static) -> Self {
        Self(Arc::new(Inner {
            next: AtomicU64::new(1),
            jobs: Mutex::default(),
            slots: Semaphore::new(PARALLEL),
            notify: Box::new(notify),
        }))
    }

    /// Uploads local files and folders into the `to` folder.
    pub fn upload(&self, sftp: Sftp, server: &str, sources: Vec<PathBuf>, to: &str) -> u64 {
        let name = match sources.as_slice() {
            [one] => one.file_name().unwrap_or(one.as_os_str()).to_string_lossy().into_owned(),
            many => several(many.len()),
        };
        self.add(sftp, server, name, to.into(), Work::Upload { sources, to: to.into() })
    }

    /// Downloads remote files and folders into the `to` folder on this computer.
    pub fn download(&self, sftp: Sftp, server: &str, sources: Vec<String>, to: PathBuf) -> u64 {
        let name = match sources.as_slice() {
            [one] => split(one).1.to_owned(),
            many => several(many.len()),
        };
        self.add(sftp, server, name, to.to_string_lossy().into_owned(), Work::Download { sources, to })
    }

    fn add(&self, sftp: Sftp, server: &str, name: String, to: String, work: Work) -> u64 {
        let id = self.0.next.fetch_add(1, Ordering::Relaxed);
        let view = Transfer {
            id,
            direction: match work {
                Work::Upload { .. } => Direction::Upload,
                Work::Download { .. } => Direction::Download,
            },
            server: server.into(),
            name,
            to,
            state: TransferState::Waiting,
            done: 0,
            total: 0,
            files_done: 0,
            files_total: 0,
            message: None,
        };
        let job = Arc::new(Job {
            work,
            view: Mutex::new(view),
            control: watch::Sender::new(Control::Run),
            resume: Mutex::default(),
        });
        self.0.jobs.lock().unwrap().insert(id, job.clone());
        self.spawn(job, sftp);
        id
    }

    pub fn pause(&self, id: u64) {
        self.steer(id, Control::Pause, TransferState::Running, TransferState::Paused);
    }

    pub fn resume(&self, id: u64) {
        self.steer(id, Control::Run, TransferState::Paused, TransferState::Running);
    }

    fn steer(&self, id: u64, control: Control, from: TransferState, to: TransferState) {
        let Some(job) = self.job(id) else { return };
        if self.0.change(&job, |view| {
            let applies = view.state == from;
            if applies {
                view.state = to;
            }
            applies
        }) {
            job.control.send_replace(control);
        }
    }

    pub fn cancel(&self, id: u64) {
        if let Some(job) = self.job(id) {
            job.control.send_replace(Control::Cancel);
        }
    }

    /// Continues a stopped job; finished files are not sent again. `overwrite` is set when the user
    /// has agreed to replace the files at the target.
    pub fn retry(&self, id: u64, sftp: Sftp, overwrite: bool) {
        let Some(job) = self.job(id) else { return };
        let ready = self.0.change(&job, |view| {
            let stopped = matches!(
                view.state,
                TransferState::Conflict | TransferState::Failed | TransferState::Cancelled
            );
            if stopped {
                view.state = TransferState::Waiting;
                view.message = None;
            }
            stopped
        });
        if ready {
            job.control.send_replace(Control::Run);
            job.resume.lock().unwrap().overwrite |= overwrite;
            self.spawn(job, sftp);
        }
    }

    /// Removes a finished or stopped job from the list; leaves a running job alone.
    pub fn forget(&self, id: u64) -> bool {
        let mut jobs = self.0.jobs.lock().unwrap();
        let active = jobs.get(&id).is_some_and(|job| {
            matches!(
                job.view.lock().unwrap().state,
                TransferState::Waiting | TransferState::Running | TransferState::Paused
            )
        });
        !active && jobs.remove(&id).is_some()
    }

    pub fn server_of(&self, id: u64) -> Option<String> {
        self.job(id).map(|job| job.view.lock().unwrap().server.clone())
    }

    fn job(&self, id: u64) -> Option<Arc<Job>> {
        self.0.jobs.lock().unwrap().get(&id).cloned()
    }

    fn spawn(&self, job: Arc<Job>, sftp: Sftp) {
        let inner = self.0.clone();
        tokio::spawn(async move {
            let control = job.control.subscribe();
            let work = async {
                let _slot = inner.slots.acquire().await.expect("the queue is never closed");
                run(&inner, &job, &sftp).await
            };
            let outcome = steered(work, control).await;
            if outcome.is_none() {
                // A partial file must not look complete.
                let partial = job.resume.lock().unwrap().partial.take();
                match partial {
                    Some(Partial::Remote(path)) => drop(sftp.remove_file(&path).await),
                    Some(Partial::Local(path)) => drop(tokio::fs::remove_file(path).await),
                    None => {}
                }
            }
            inner.change(&job, |view| {
                (view.state, view.message) = match outcome {
                    Some(Ok(())) => (TransferState::Done, None),
                    Some(Err(Stop::Conflict(message))) => (TransferState::Conflict, Some(message)),
                    Some(Err(Stop::Failed(error))) => (TransferState::Failed, Some(error.to_string())),
                    None => (TransferState::Cancelled, None),
                };
                true
            });
        });
    }
}

fn several(count: usize) -> String {
    format!("{count} items")
}

impl Inner {
    /// `change` returns `true` if it changed something, and the UI is notified.
    fn change(&self, job: &Job, change: impl FnOnce(&mut Transfer) -> bool) -> bool {
        // The lock is held while notifying, so that two changes cannot reach the UI in the wrong
        // order.
        let mut view = job.view.lock().unwrap();
        let changed = change(&mut view);
        if changed {
            (self.notify)(&view);
        }
        changed
    }
}

/// Makes a job pausable and cancellable. A paused job is not polled; a cancelled job is dropped and
/// `None` is returned.
async fn steered<F: Future>(work: F, mut control: watch::Receiver<Control>) -> Option<F::Output> {
    let mut work = pin!(work);
    loop {
        let now = *control.borrow_and_update();
        match now {
            Control::Cancel => return None,
            Control::Pause => control.changed().await.ok()?,
            Control::Run => tokio::select! {
                biased;
                changed = control.changed() => changed.ok()?,
                output = &mut work => return Some(output),
            },
        }
    }
}

enum Stop {
    Conflict(String),
    Failed(Error),
}

impl<E: Into<Error>> From<E> for Stop {
    fn from(error: E) -> Self {
        Self::Failed(error.into())
    }
}

async fn run(inner: &Inner, job: &Job, sftp: &Sftp) -> std::result::Result<(), Stop> {
    inner.change(job, |view| {
        view.state = TransferState::Running;
        true
    });
    let plan = match &job.work {
        Work::Upload { sources, to } => plan_upload(sftp, sources.clone(), to.clone()).await?,
        Work::Download { sources, to } => plan_download(sftp, sources, to).await?,
    };

    let (finished, partial, overwrite) = {
        let resume = job.resume.lock().unwrap();
        (resume.finished.clone(), resume.partial.clone(), resume.overwrite)
    };
    let (mut done, mut files_done) = (0, 0);
    let total = plan.files.iter().map(|f| f.size).sum();
    let files_total = plan.files.len();
    let mut waiting = Vec::new();
    let mut conflicts = Vec::new();
    for file in plan.files {
        if finished.contains(&file.remote) {
            done += file.size;
            files_done += 1;
            continue;
        }
        if file.taken && partial != Some(Partial::Remote(file.remote.clone())) {
            conflicts.push(split(&file.remote).1.to_owned());
        }
        waiting.push(file);
    }
    inner.change(job, |view| {
        (view.done, view.total) = (done, total);
        (view.files_done, view.files_total) = (files_done, files_total);
        true
    });
    if !overwrite && !conflicts.is_empty() {
        return Err(Stop::Conflict(match conflicts.as_slice() {
            [one] => format!("\"{one}\" already exists there"),
            many => format!("{} files already exist there", many.len()),
        }));
    }

    for dir in plan.new_dirs {
        match dir {
            NewDir::Remote(path) => sftp.create_dir(&path).await?,
            NewDir::Local(path) => {
                tokio::fs::create_dir_all(&path).await.map_err(|e| Error::local(&path, e))?;
            }
        }
    }
    for file in waiting {
        copy(inner, job, sftp, &file, done).await?;
        done += file.size;
        files_done += 1;
        job.resume.lock().unwrap().finished.insert(file.remote);
        inner.change(job, |view| {
            (view.done, view.files_done) = (done, files_done);
            true
        });
    }
    Ok(())
}

/// What a job will do. Made before anything is written.
#[derive(Default)]
struct Plan {
    /// Folders missing at the target; parent folders come first.
    new_dirs: Vec<NewDir>,
    files: Vec<PlannedFile>,
}

enum NewDir {
    Remote(String),
    Local(PathBuf),
}

struct PlannedFile {
    local: PathBuf,
    remote: String,
    size: u64,
    modified: Option<u32>,
    /// The target already has a file with this name.
    taken: bool,
}

/// Folders and files found on this computer, with the remote path each one will get.
#[derive(Default)]
struct Scan {
    dirs: Vec<String>,
    files: Vec<(PathBuf, String, u64)>,
}

fn scan(sources: &[PathBuf], to: &str) -> std::io::Result<Scan> {
    fn visit(found: &mut Scan, local: PathBuf, dir: &str) -> std::io::Result<()> {
        let name = local.file_name().ok_or(std::io::ErrorKind::InvalidInput)?.to_string_lossy().into_owned();
        let remote = join_remote(dir, &name);
        let meta = std::fs::metadata(&local)?;
        if meta.is_dir() {
            found.dirs.push(remote.clone());
            for child in std::fs::read_dir(&local)? {
                let child = child?;
                // A link to a folder can point to its own parent; following it would never end the
                // scan.
                if child.file_type()?.is_symlink() && child.path().is_dir() {
                    continue;
                }
                visit(found, child.path(), &remote)?;
            }
        } else {
            found.files.push((local, remote, meta.len()));
        }
        Ok(())
    }
    let mut found = Scan::default();
    for source in sources {
        visit(&mut found, source.clone(), to)?;
    }
    Ok(found)
}

async fn names(sftp: &Sftp, dir: &str) -> Result<HashMap<String, EntryKind>> {
    Ok(sftp.list(dir).await?.into_iter().map(|e| (e.name, e.kind)).collect())
}

fn split(remote: &str) -> (&str, &str) {
    match remote.rsplit_once('/') {
        Some(("", name)) => ("/", name),
        Some(parts) => parts,
        None => ("", remote),
    }
}

async fn plan_upload(sftp: &Sftp, sources: Vec<PathBuf>, to: String) -> Result<Plan> {
    let root = to.clone();
    let found =
        tokio::task::spawn_blocking(move || scan(&sources, &root)).await.map_err(std::io::Error::other)??;

    // What exists at the target is learned before writing starts; new folders are not listed.
    let mut existing = HashMap::from([(to.clone(), names(sftp, &to).await?)]);
    let mut plan = Plan::default();
    for dir in found.dirs {
        let (parent, name) = split(&dir);
        match existing.get(parent).and_then(|names| names.get(name)) {
            Some(EntryKind::File | EntryKind::Other) => return Err(Error::AlreadyExists(dir)),
            Some(_) => {
                let inside = names(sftp, &dir).await?;
                existing.insert(dir, inside);
            }
            None => plan.new_dirs.push(NewDir::Remote(dir)),
        }
    }
    for (local, remote, size) in found.files {
        let (parent, name) = split(&remote);
        let taken = existing.get(parent).and_then(|names| names.get(name)).copied();
        if taken == Some(EntryKind::Dir) {
            return Err(Error::AlreadyExists(remote));
        }
        plan.files.push(PlannedFile { local, remote, size, modified: None, taken: taken.is_some() });
    }
    Ok(plan)
}

/// Picks the local path for a remote name. Two remote names can become the same local name, because
/// some characters are replaced and Windows and macOS ignore case; the later one gets a number.
fn place(dir: &Path, name: &str, used: &mut HashSet<String>) -> PathBuf {
    let name = if cfg!(windows) { crate::windows_safe_name(name) } else { name.to_owned() };
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name.as_str(), String::new()),
    };
    let mut path = dir.join(&name);
    let mut number = 2;
    while !used.insert(path.to_string_lossy().to_lowercase()) {
        path = dir.join(format!("{stem} ({number}){extension}"));
        number += 1;
    }
    path
}

async fn plan_download(sftp: &Sftp, sources: &[String], to: &Path) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut used = HashSet::new();
    for source in sources {
        let entry = sftp.stat(source).await?;
        // The name becomes part of a local path, so it must not lead out of the target folder.
        if matches!(entry.name.as_str(), "" | "." | "..") {
            return Err(Error::NotFound(source.clone()));
        }
        // Reading a device or a socket may never end.
        if entry.kind == EntryKind::Other {
            return Err(Error::NotAFile(source.clone()));
        }
        let top = place(to, &entry.name, &mut used);
        if entry.kind != EntryKind::Dir {
            add_file(&mut plan, source.clone(), &entry, top).await?;
            continue;
        }
        add_dir(&mut plan, &top).await?;
        let mut dirs = HashMap::from([(source.trim_end_matches('/').to_owned(), top)]);
        for item in sftp.walk(source).await? {
            // `walk` returns parents first, so the parent already has its local path.
            let Some(parent) = dirs.get(split(&item.remote).0).cloned() else { continue };
            let mut entry = item.entry;
            if entry.kind == EntryKind::Symlink {
                // Links to files are downloaded as files. Links to folders could lead back to a
                // parent and are skipped, like links that lead nowhere.
                match sftp.stat(&item.remote).await {
                    Ok(end) if end.kind == EntryKind::File => entry = end,
                    _ => continue,
                }
            }
            match entry.kind {
                EntryKind::Dir => {
                    let local = place(&parent, &entry.name, &mut used);
                    add_dir(&mut plan, &local).await?;
                    dirs.insert(item.remote, local);
                }
                EntryKind::File => {
                    let local = place(&parent, &entry.name, &mut used);
                    add_file(&mut plan, item.remote, &entry, local).await?;
                }
                EntryKind::Other | EntryKind::Symlink => {}
            }
        }
    }
    Ok(plan)
}

async fn local_kind(path: &Path) -> Result<Option<bool>> {
    match tokio::fs::metadata(path).await {
        Ok(meta) => Ok(Some(meta.is_dir())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::local(path, error)),
    }
}

async fn add_dir(plan: &mut Plan, local: &Path) -> Result<()> {
    match local_kind(local).await? {
        Some(true) => {}
        Some(false) => return Err(Error::AlreadyExists(local.display().to_string())),
        None => plan.new_dirs.push(NewDir::Local(local.to_owned())),
    }
    Ok(())
}

async fn add_file(plan: &mut Plan, remote: String, entry: &Entry, local: PathBuf) -> Result<()> {
    let found = local_kind(&local).await?;
    if found == Some(true) {
        return Err(Error::AlreadyExists(local.display().to_string()));
    }
    let taken = found.is_some();
    plan.files.push(PlannedFile { local, remote, size: entry.size, modified: entry.modified, taken });
    Ok(())
}

async fn copy(inner: &Inner, job: &Job, sftp: &Sftp, file: &PlannedFile, before: u64) -> Result<()> {
    let partial = match job.work {
        // When overwriting an existing remote file, cancelling must not delete it.
        Work::Upload { .. } if file.taken => None,
        Work::Upload { .. } => Some(Partial::Remote(file.remote.clone())),
        Work::Download { .. } => Some(Partial::Local(part_path(&file.local))),
    };
    // The unfinished file of a download has a name of its own, so it can be noted right away.
    let mut started = matches!(partial, Some(Partial::Local(_)));
    if started {
        job.resume.lock().unwrap().partial.clone_from(&partial);
    }
    let mut reported = Instant::now();
    let progress = |bytes| {
        if !started {
            started = true;
            if partial.is_some() {
                job.resume.lock().unwrap().partial.clone_from(&partial);
            }
        }
        if reported.elapsed() >= REPORT_EVERY {
            reported = Instant::now();
            inner.change(job, |view| {
                view.done = before + bytes;
                true
            });
        }
    };
    match job.work {
        Work::Upload { .. } => sftp.upload(&file.local, &file.remote, file.taken, progress).await?,
        Work::Download { .. } => {
            let bytes = sftp.download(&file.remote, &file.local, file.taken, progress).await?;
            keep_date(file).await;
            bytes
        }
    };
    job.resume.lock().unwrap().partial = None;
    Ok(())
}

/// Gives a downloaded file its date on the server. A file with the wrong date is still a good
/// download, so failures are ignored.
async fn keep_date(file: &PlannedFile) {
    let Some(seconds) = file.modified else { return };
    let local = file.local.clone();
    let at = std::time::UNIX_EPOCH + Duration::from_secs(seconds.into());
    let set = move || std::fs::File::options().write(true).open(local)?.set_modified(at);
    let _ = tokio::task::spawn_blocking(set).await;
}
