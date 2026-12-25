use std::{
    collections::{BTreeMap, HashMap, HashSet},
    future::{Future, poll_fn},
    path::{Path, PathBuf},
    pin::pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    task::Poll,
    time::{Duration, Instant},
};

use futures_util::{StreamExt, TryStreamExt, stream, stream::FuturesUnordered};
use serde::{Deserialize, Serialize};
use tokio::sync::{Semaphore, watch};

use crate::{
    Entry, EntryKind, Error, Result, Storage, join_remote,
    storage::{UploadStep, part_path},
};

/// Number of jobs that run at the same time. The rest wait in the queue.
const PARALLEL: usize = 2;
/// Files of one job that are copied at the same time. Each small file costs several round trips, so
/// one by one they take minutes on a distant server however fast the link is.
const FILES_AT_ONCE: usize = 22;
/// No further file is started while this many bytes are being copied: large files gain nothing.
const BYTES_AT_ONCE: u64 = 4 << 20;
const SETTLE_TIMEOUT: Duration = Duration::from_secs(5);
/// Conflicts that are described to the user one by one; the message has the full number.
const MAX_CONFLICTS: usize = 200;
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

/// What to do with files that exist at the target already.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OnConflict {
    Overwrite,
    /// Overwrite only files that are older than the ones being sent.
    Newer,
    Skip,
}

/// A file that exists at the target. Dates are Unix times in seconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    /// Path from the target folder.
    pub name: String,
    pub size: u64,
    pub modified: Option<u32>,
    pub old_size: u64,
    pub old_modified: Option<u32>,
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
    /// Files left out because they exist at the target.
    pub skipped: usize,
    pub message: Option<String>,
    /// Filled only while the job waits for a decision.
    pub conflicts: Vec<Conflict>,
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
    /// The files this job created but has not finished.
    partial: HashSet<Partial>,
    /// Files that may or may not exist at the target yet, because the server was just asked to create
    /// or rename them.
    unsettled: HashSet<String>,
    /// The user's decision. Without one the job stops before it writes anything.
    on_conflict: Option<OnConflict>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Partial {
    Remote(String),
    Local(PathBuf),
}

enum Work {
    Upload { sources: Vec<PathBuf>, to: String },
    Download { sources: Vec<String>, to: PathBuf },
}

impl Work {
    /// Where a file goes, seen from the target folder.
    fn relative(&self, file: &PlannedFile) -> String {
        match self {
            Self::Upload { to, .. } => file
                .remote
                .strip_prefix(to.as_str())
                .unwrap_or(&file.remote)
                .trim_start_matches('/')
                .to_owned(),
            Self::Download { to, .. } => {
                let path = file.local.strip_prefix(to).unwrap_or(&file.local);
                path.to_string_lossy().replace('\\', "/")
            }
        }
    }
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
    pub fn upload(&self, storage: impl Into<Storage>, server: &str, sources: Vec<PathBuf>, to: &str) -> u64 {
        let name = match sources.as_slice() {
            [one] => one.file_name().unwrap_or(one.as_os_str()).to_string_lossy().into_owned(),
            many => several(many.len()),
        };
        self.add(storage.into(), server, name, to.into(), Work::Upload { sources, to: to.into() })
    }

    /// Downloads remote files and folders into the `to` folder on this computer.
    pub fn download(&self, storage: impl Into<Storage>, server: &str, sources: Vec<String>, to: PathBuf) -> u64 {
        let name = match sources.as_slice() {
            [one] => split(one).1.to_owned(),
            many => several(many.len()),
        };
        self.add(storage.into(), server, name, to.to_string_lossy().into_owned(), Work::Download { sources, to })
    }

    fn add(&self, storage: Storage, server: &str, name: String, to: String, work: Work) -> u64 {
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
            skipped: 0,
            message: None,
            conflicts: Vec::new(),
        };
        let job = Arc::new(Job {
            work,
            view: Mutex::new(view),
            control: watch::Sender::new(Control::Run),
            resume: Mutex::default(),
        });
        self.0.jobs.lock().unwrap().insert(id, job.clone());
        self.spawn(job, storage);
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

    /// Cancels everything and returns when no unfinished file is left behind, or after a few seconds
    /// if a server no longer answers.
    pub async fn stop_all(&self) {
        let jobs: Vec<u64> = self.0.jobs.lock().unwrap().keys().copied().collect();
        jobs.into_iter().for_each(|id| self.cancel(id));
        let stopped = async {
            while self.active() > 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let _ = tokio::time::timeout(SETTLE_TIMEOUT + Duration::from_secs(1), stopped).await;
    }

    /// Number of jobs that are not finished or stopped.
    pub fn active(&self) -> usize {
        self.0.jobs.lock().unwrap().values().filter(|job| is_active(job.view.lock().unwrap().state)).count()
    }

    /// Continues a stopped job; finished files are not sent again. `on_conflict` is the user's
    /// decision about files that exist at the target, if there is one.
    pub fn retry(&self, id: u64, storage: impl Into<Storage>, on_conflict: Option<OnConflict>) {
        let Some(job) = self.job(id) else { return };
        let ready = self.0.change(&job, |view| {
            let stopped = matches!(
                view.state,
                TransferState::Conflict | TransferState::Failed | TransferState::Cancelled
            );
            if stopped {
                view.state = TransferState::Waiting;
                view.message = None;
                view.conflicts.clear();
            }
            stopped
        });
        if ready {
            job.control.send_replace(Control::Run);
            if on_conflict.is_some() {
                job.resume.lock().unwrap().on_conflict = on_conflict;
            }
            self.spawn(job, storage.into());
        }
    }

    /// Removes a finished or stopped job from the list; leaves a running job alone.
    pub fn forget(&self, id: u64) -> bool {
        let mut jobs = self.0.jobs.lock().unwrap();
        let active = jobs.get(&id).is_some_and(|job| is_active(job.view.lock().unwrap().state));
        !active && jobs.remove(&id).is_some()
    }

    pub fn server_of(&self, id: u64) -> Option<String> {
        self.job(id).map(|job| job.view.lock().unwrap().server.clone())
    }

    fn job(&self, id: u64) -> Option<Arc<Job>> {
        self.0.jobs.lock().unwrap().get(&id).cloned()
    }

    fn spawn(&self, job: Arc<Job>, storage: Storage) {
        let inner = self.0.clone();
        tokio::spawn(async move {
            let control = job.control.subscribe();
            let work = async {
                let _slot = inner.slots.acquire().await.expect("the queue is never closed");
                run(&inner, &job, &storage).await
            };
            let settled = || job.resume.lock().unwrap().unsettled.is_empty();
            let outcome = steered(work, control, settled).await;
            if outcome.is_none() {
                // A partial file must not look complete.
                let partial = std::mem::take(&mut job.resume.lock().unwrap().partial);
                remove_partial(&storage, partial).await;
            }
            inner.change(&job, |view| {
                (view.state, view.message) = match outcome {
                    Some(Ok(())) => (TransferState::Done, None),
                    Some(Err(Stop::Conflict(message, conflicts))) => {
                        view.conflicts = conflicts;
                        (TransferState::Conflict, Some(message))
                    }
                    Some(Err(Stop::Failed(error))) => (TransferState::Failed, Some(error.to_string())),
                    None => (TransferState::Cancelled, None),
                };
                true
            });
        });
    }
}

fn is_active(state: TransferState) -> bool {
    matches!(state, TransferState::Waiting | TransferState::Running | TransferState::Paused)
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

/// Makes a job pausable and cancellable. A paused job is not polled. A cancelled job is dropped once
/// it is `settled`, that is, once it is known which files it has to clean up; `None` is returned.
async fn steered<F: Future>(
    work: F,
    mut control: watch::Receiver<Control>,
    settled: impl Fn() -> bool,
) -> Option<F::Output> {
    let mut work = pin!(work);
    loop {
        let now = *control.borrow_and_update();
        match now {
            Control::Cancel => {
                let settle = poll_fn(|cx| {
                    let ready = settled() || work.as_mut().poll(cx).is_ready() || settled();
                    if ready { Poll::Ready(()) } else { Poll::Pending }
                });
                // The server may no longer answer.
                let _ = tokio::time::timeout(SETTLE_TIMEOUT, settle).await;
                return None;
            }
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
    Conflict(String, Vec<Conflict>),
    Failed(Error),
}

impl<E: Into<Error>> From<E> for Stop {
    fn from(error: E) -> Self {
        Self::Failed(error.into())
    }
}

async fn run(inner: &Inner, job: &Job, storage: &Storage) -> std::result::Result<(), Stop> {
    inner.change(job, |view| {
        view.state = TransferState::Running;
        true
    });
    let plan = match &job.work {
        Work::Upload { sources, to } => plan_upload(storage, sources.clone(), to.clone()).await?,
        Work::Download { sources, to } => plan_download(storage, sources, to).await?,
    };

    let (finished, left, on_conflict) = {
        let mut resume = job.resume.lock().unwrap();
        resume.unsettled.clear();
        (resume.finished.clone(), std::mem::take(&mut resume.partial), resume.on_conflict)
    };
    // An earlier try could not remove these, because the connection was gone.
    remove_partial(storage, left).await;

    let (mut done, mut files_done, mut total, mut files_total, mut skipped) = (0, 0, 0, 0, 0);
    let mut waiting = Vec::new();
    let mut conflicts = Vec::new();
    for file in plan.files {
        if finished.contains(&file.remote) {
            done += file.size;
            files_done += 1;
        } else if let Some(old) = &file.taken {
            let skip = match on_conflict {
                Some(OnConflict::Overwrite) | None => false,
                Some(OnConflict::Newer) => {
                    file.modified.zip(old.modified).is_none_or(|(new, old)| new <= old)
                }
                Some(OnConflict::Skip) => true,
            };
            if skip {
                skipped += 1;
                continue;
            }
            conflicts.push(Conflict {
                name: job.work.relative(&file),
                size: file.size,
                modified: file.modified,
                old_size: old.size,
                old_modified: old.modified,
            });
        }
        total += file.size;
        files_total += 1;
        if !finished.contains(&file.remote) {
            waiting.push(file);
        }
    }
    inner.change(job, |view| {
        (view.done, view.total) = (done, total);
        (view.files_done, view.files_total, view.skipped) = (files_done, files_total, skipped);
        true
    });
    if on_conflict.is_none() && !conflicts.is_empty() {
        let message = match conflicts.as_slice() {
            [one] => format!("\"{}\" already exists there", split(&one.name).1),
            many => format!("{} files already exist there", many.len()),
        };
        conflicts.truncate(MAX_CONFLICTS);
        return Err(Stop::Conflict(message, conflicts));
    }

    create_dirs(storage, plan.new_dirs).await?;

    let progress = Mutex::new(Progress { done, reported: Instant::now() });
    let mut waiting = waiting.into_iter().peekable();
    let mut copying = FuturesUnordered::new();
    let mut bytes = 0;
    let mut failed = None;
    loop {
        while failed.is_none()
            && *job.control.borrow() != Control::Cancel
            && copying.len() < FILES_AT_ONCE
            && let Some(file) = waiting.next_if(|next| copying.is_empty() || bytes + next.size <= BYTES_AT_ONCE)
        {
            bytes += file.size;
            let progress = &progress;
            copying.push(async move { (copy(inner, job, storage, &file, progress).await, file) });
        }
        let Some((copied, file)) = copying.next().await else {
            break;
        };
        bytes -= file.size;
        match copied {
            Ok(()) => {
                files_done += 1;
                job.resume.lock().unwrap().finished.insert(file.remote);
                report(inner, job, &progress, |view| view.files_done = files_done);
            }
            // The files already being copied are finished first, so that none is left half done.
            Err(error) => failed = failed.or(Some(error)),
        }
    }
    if let Some(error) = failed {
        return Err(error.into());
    }
    // A file may have changed its size since the plan was made.
    inner.change(job, |view| {
        view.done = view.total;
        false
    });
    Ok(())
}

async fn remove_partial(storage: &Storage, files: HashSet<Partial>) {
    let remove = async |file| match file {
        Partial::Remote(part) => drop(storage.remove_part(&part).await),
        Partial::Local(path) => drop(tokio::fs::remove_file(path).await),
    };
    stream::iter(files).for_each_concurrent(FILES_AT_ONCE, remove).await;
}

/// Bytes copied by all files of a job together.
struct Progress {
    done: u64,
    reported: Instant,
}

/// Tells the UI, unless it was told a moment ago. The last state always reaches it, because the job
/// reports its end.
fn report(inner: &Inner, job: &Job, progress: &Mutex<Progress>, change: impl FnOnce(&mut Transfer)) {
    let (done, due) = {
        let mut progress = progress.lock().unwrap();
        let due = progress.reported.elapsed() >= REPORT_EVERY;
        if due {
            progress.reported = Instant::now();
        }
        (progress.done, due)
    };
    inner.change(job, |view| {
        view.done = done;
        change(view);
        due
    });
}

async fn create_dirs(storage: &Storage, dirs: Vec<NewDir>) -> Result<()> {
    let mut remote = Vec::new();
    for dir in dirs {
        match dir {
            NewDir::Remote(path) => remote.push(path),
            NewDir::Local(path) => {
                tokio::fs::create_dir_all(&path).await.map_err(|e| Error::local(&path, e))?;
            }
        }
    }
    for level in by_depth(remote) {
        let create = async |path: String| storage.create_dir(&path).await;
        stream::iter(level).map(Ok).try_for_each_concurrent(FILES_AT_ONCE, create).await?;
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
    /// The file with this name that the target has already.
    taken: Option<Taken>,
}

struct Taken {
    size: u64,
    modified: Option<u32>,
}

/// Folders and files found on this computer, with the remote path each one will get.
/// macOS programs often store "ü" as "u" and a separate accent. On a server that is a different name
/// that looks the same, so the usual form is sent instead.
fn remote_name(name: &str) -> String {
    #[cfg(target_os = "macos")]
    return unicode_normalization::UnicodeNormalization::nfc(name).collect();
    #[cfg(not(target_os = "macos"))]
    name.to_owned()
}

#[derive(Default)]
struct Scan {
    dirs: Vec<String>,
    /// Local path, remote path, size and date.
    files: Vec<(PathBuf, String, u64, Option<u32>)>,
}

fn modified(meta: &std::fs::Metadata) -> Option<u32> {
    let since = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    since.as_secs().try_into().ok()
}

fn scan(sources: &[PathBuf], to: &str) -> std::io::Result<Scan> {
    fn visit(found: &mut Scan, local: PathBuf, dir: &str) -> std::io::Result<()> {
        let name = remote_name(&local.file_name().ok_or(std::io::ErrorKind::InvalidInput)?.to_string_lossy());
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
            found.files.push((local, remote, meta.len(), modified(&meta)));
        }
        Ok(())
    }
    let mut found = Scan::default();
    for source in sources {
        visit(&mut found, source.clone(), to)?;
    }
    Ok(found)
}

fn by_name(entries: Vec<Entry>) -> HashMap<String, Entry> {
    entries.into_iter().map(|e| (e.name.clone(), e)).collect()
}

/// Remote folders of the same depth do not depend on each other. The top ones come first.
fn by_depth(dirs: impl IntoIterator<Item = String>) -> impl Iterator<Item = Vec<String>> {
    let mut levels: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for dir in dirs {
        levels.entry(dir.matches('/').count()).or_default().push(dir);
    }
    levels.into_values()
}

fn split(remote: &str) -> (&str, &str) {
    match remote.rsplit_once('/') {
        Some(("", name)) => ("/", name),
        Some(parts) => parts,
        None => ("", remote),
    }
}

async fn plan_upload(storage: &Storage, sources: Vec<PathBuf>, to: String) -> Result<Plan> {
    let root = to.clone();
    let found =
        tokio::task::spawn_blocking(move || scan(&sources, &root)).await.map_err(std::io::Error::other)??;

    // What exists at the target is learned before writing starts; new folders are not listed.
    let mut existing = HashMap::from([(to.clone(), by_name(storage.list(&to).await?))]);
    let mut plan = Plan::default();
    for level in by_depth(found.dirs) {
        let mut present = Vec::new();
        for dir in level {
            let (parent, name) = split(&dir);
            match existing.get(parent).and_then(|names| names.get(name)).map(|e| e.kind) {
                Some(EntryKind::File | EntryKind::Other) => return Err(Error::AlreadyExists(dir)),
                Some(_) => present.push(dir),
                None => plan.new_dirs.push(NewDir::Remote(dir)),
            }
        }
        let lists: Vec<_> = storage.list_all(present.clone()).try_collect().await?;
        existing.extend(present.into_iter().zip(lists.into_iter().map(by_name)));
    }
    for (local, remote, size, modified) in found.files {
        let (parent, name) = split(&remote);
        let mut taken = existing.get(parent).and_then(|names| names.get(name)).cloned();
        if taken.as_ref().is_some_and(|old| old.kind == EntryKind::Symlink) {
            // The size and date of the link itself say nothing.
            taken = storage.stat(&remote).await.ok().or(taken);
        }
        if taken.as_ref().is_some_and(|old| old.kind == EntryKind::Dir) {
            return Err(Error::AlreadyExists(remote));
        }
        let taken = taken.map(|old| Taken { size: old.size, modified: old.modified });
        plan.files.push(PlannedFile { local, remote, size, modified, taken });
    }
    Ok(plan)
}

/// Picks the local path for a remote name. Two remote names can become the same local name, because
/// some characters are replaced and Windows and macOS ignore case; the later one gets a number.
pub fn place(dir: &Path, name: &str, used: &mut HashSet<String>) -> PathBuf {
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

async fn plan_download(storage: &Storage, sources: &[String], to: &Path) -> Result<Plan> {
    let mut plan = Plan::default();
    let mut used = HashSet::new();
    for source in sources {
        let entry = storage.stat(source).await?;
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
        for item in storage.walk(source).await? {
            // `walk` returns parents first, so the parent already has its local path.
            let Some(parent) = dirs.get(split(&item.remote).0).cloned() else {
                continue;
            };
            let mut entry = item.entry;
            if entry.kind == EntryKind::Symlink {
                // Links to files are downloaded as files. Links to folders could lead back to a
                // parent and are skipped, like links that lead nowhere.
                match storage.stat(&item.remote).await {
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

async fn local_meta(path: &Path) -> Result<Option<std::fs::Metadata>> {
    match tokio::fs::metadata(path).await {
        Ok(meta) => Ok(Some(meta)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::local(path, error)),
    }
}

async fn add_dir(plan: &mut Plan, local: &Path) -> Result<()> {
    match local_meta(local).await?.map(|meta| meta.is_dir()) {
        Some(true) => {}
        Some(false) => return Err(Error::AlreadyExists(local.display().to_string())),
        None => plan.new_dirs.push(NewDir::Local(local.to_owned())),
    }
    Ok(())
}

async fn add_file(plan: &mut Plan, remote: String, entry: &Entry, local: PathBuf) -> Result<()> {
    let found = local_meta(&local).await?;
    if found.as_ref().is_some_and(|meta| meta.is_dir()) {
        return Err(Error::AlreadyExists(local.display().to_string()));
    }
    let taken = found.map(|meta| Taken { size: meta.len(), modified: modified(&meta) });
    plan.files.push(PlannedFile { local, remote, size: entry.size, modified: entry.modified, taken });
    Ok(())
}

async fn copy(
    inner: &Inner,
    job: &Job,
    storage: &Storage,
    file: &PlannedFile,
    progress: &Mutex<Progress>,
) -> Result<()> {
    // What to remove if this is stopped.
    let partial = Mutex::new(None);
    let unsettled = |yes: bool| {
        let mut resume = job.resume.lock().unwrap();
        if yes {
            resume.unsettled.insert(file.remote.clone())
        } else {
            resume.unsettled.remove(&file.remote)
        };
    };
    let started = |part: Option<Partial>| {
        if let Some(part) = &part {
            job.resume.lock().unwrap().partial.insert(part.clone());
        }
        *partial.lock().unwrap() = part;
        unsettled(false);
    };
    unsettled(true);
    let mut before = 0;
    let mut on_bytes = |bytes: u64| {
        let mut progress_now = progress.lock().unwrap();
        // A piece that has to be sent again takes the number back.
        progress_now.done = progress_now.done + bytes - before;
        drop(progress_now);
        before = bytes;
        report(inner, job, progress, |_| {});
    };
    let overwrite = file.taken.is_some();
    let copied = match job.work {
        Work::Upload { .. } => {
            let on_step = |step| match step {
                UploadStep::Started(part) => started(part.map(Partial::Remote)),
                UploadStep::Sent(bytes) => on_bytes(bytes),
                UploadStep::Finishing => unsettled(true),
            };
            storage.upload(&file.local, &file.remote, overwrite, on_step).await
        }
        Work::Download { .. } => {
            let mut first = true;
            let on_bytes = |bytes| {
                if std::mem::take(&mut first) {
                    started(Some(Partial::Local(part_path(&file.local))));
                }
                on_bytes(bytes);
            };
            storage.download(&file.remote, &file.local, overwrite, on_bytes).await
        }
    };
    if copied.is_ok()
        && let Some(partial) = partial.lock().unwrap().take()
    {
        job.resume.lock().unwrap().partial.remove(&partial);
    }
    unsettled(false);
    copied?;
    if matches!(job.work, Work::Download { .. }) {
        keep_date(file).await;
    }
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
