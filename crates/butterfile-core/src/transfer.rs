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

use crate::{EntryKind, Error, Result, Sftp, join_remote};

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

/// A job as the UI sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transfer {
    pub id: u64,
    pub server: String,
    pub name: String,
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
    uploaded: HashSet<String>,
    /// The file this job created but could not finish.
    partial: Option<String>,
    overwrite: bool,
}

struct Job {
    sources: Vec<PathBuf>,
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

/// The upload queue. Must be used from within a Tokio runtime.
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
        let id = self.0.next.fetch_add(1, Ordering::Relaxed);
        let name = match sources.as_slice() {
            [one] => one.file_name().unwrap_or(one.as_os_str()).to_string_lossy().into_owned(),
            many => format!("{} öğe", many.len()),
        };
        let view = Transfer {
            id,
            server: server.into(),
            name,
            to: to.into(),
            state: TransferState::Waiting,
            done: 0,
            total: 0,
            files_done: 0,
            files_total: 0,
            message: None,
        };
        let job = Arc::new(Job {
            sources,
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
                if let Some(partial) = partial {
                    let _ = sftp.remove_file(&partial).await;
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

#[derive(Default)]
struct Plan {
    /// Parent folders come first.
    dirs: Vec<String>,
    files: Vec<PlannedFile>,
}

struct PlannedFile {
    local: PathBuf,
    dir: String,
    name: String,
    size: u64,
}

fn scan(sources: &[PathBuf], to: &str) -> std::io::Result<Plan> {
    fn visit(plan: &mut Plan, local: PathBuf, dir: &str) -> std::io::Result<()> {
        let name = local.file_name().ok_or(std::io::ErrorKind::InvalidInput)?.to_string_lossy().into_owned();
        let meta = std::fs::metadata(&local)?;
        if meta.is_dir() {
            let remote = join_remote(dir, &name);
            plan.dirs.push(remote.clone());
            for child in std::fs::read_dir(&local)? {
                let child = child?;
                // A link to a folder can point to its own parent; following it would never end the
                // scan.
                if child.file_type()?.is_symlink() && child.path().is_dir() {
                    continue;
                }
                visit(plan, child.path(), &remote)?;
            }
        } else {
            plan.files.push(PlannedFile { local, dir: dir.into(), name, size: meta.len() });
        }
        Ok(())
    }
    let mut plan = Plan::default();
    for source in sources {
        visit(&mut plan, source.clone(), to)?;
    }
    Ok(plan)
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

async fn run(inner: &Inner, job: &Job, sftp: &Sftp) -> std::result::Result<(), Stop> {
    let to = {
        let mut to = String::new();
        inner.change(job, |view| {
            view.state = TransferState::Running;
            to.clone_from(&view.to);
            true
        });
        to
    };
    let sources = job.sources.clone();
    let root = to.clone();
    let plan = tokio::task::spawn_blocking(move || scan(&sources, &root))
        .await
        .map_err(std::io::Error::other)??;

    // What exists at the target is learned before writing starts; new folders are not listed.
    let mut existing = HashMap::from([(to.clone(), names(sftp, &to).await?)]);
    let mut missing = Vec::new();
    for dir in &plan.dirs {
        let (parent, name) = split(dir);
        match existing.get(parent).and_then(|names| names.get(name)) {
            Some(EntryKind::File | EntryKind::Other) => return Err(Error::AlreadyExists(dir.clone()).into()),
            Some(_) => {
                existing.insert(dir.clone(), names(sftp, dir).await?);
            }
            None => missing.push(dir),
        }
    }

    let (uploaded, partial, overwrite) = {
        let resume = job.resume.lock().unwrap();
        (resume.uploaded.clone(), resume.partial.clone(), resume.overwrite)
    };
    let mut waiting = Vec::new();
    let mut conflicts = Vec::new();
    let (mut done, mut files_done) = (0, 0);
    let total = plan.files.iter().map(|f| f.size).sum();
    let files_total = plan.files.len();
    for file in plan.files {
        let remote = join_remote(&file.dir, &file.name);
        if uploaded.contains(&remote) {
            done += file.size;
            files_done += 1;
            continue;
        }
        let taken = existing.get(&file.dir).and_then(|names| names.get(&file.name)).copied();
        if taken == Some(EntryKind::Dir) {
            return Err(Error::AlreadyExists(remote).into());
        }
        if taken.is_some() && partial.as_ref() != Some(&remote) {
            conflicts.push(file.name.clone());
        }
        waiting.push((file, remote, taken.is_some()));
    }
    inner.change(job, |view| {
        (view.done, view.total) = (done, total);
        (view.files_done, view.files_total) = (files_done, files_total);
        true
    });
    if !overwrite && !conflicts.is_empty() {
        return Err(Stop::Conflict(match conflicts.as_slice() {
            [one] => format!("\"{one}\" hedefte zaten var"),
            many => format!("{} dosya hedefte zaten var", many.len()),
        }));
    }

    for dir in missing {
        sftp.create_dir(dir).await?;
    }
    for (file, remote, replace) in waiting {
        send(inner, job, sftp, &file.local, &remote, replace, done).await?;
        done += file.size;
        files_done += 1;
        job.resume.lock().unwrap().uploaded.insert(remote);
        inner.change(job, |view| {
            (view.done, view.files_done) = (done, files_done);
            true
        });
    }
    Ok(())
}

async fn send(
    inner: &Inner,
    job: &Job,
    sftp: &Sftp,
    local: &Path,
    remote: &str,
    replace: bool,
    before: u64,
) -> Result<()> {
    let mut reported = Instant::now();
    let mut created = false;
    let result = sftp
        .upload(local, remote, replace, |bytes| {
            if !created {
                created = true;
                // When overwriting an existing file, cancelling must not delete it.
                if !replace {
                    job.resume.lock().unwrap().partial = Some(remote.into());
                }
            }
            if reported.elapsed() >= REPORT_EVERY {
                reported = Instant::now();
                inner.change(job, |view| {
                    view.done = before + bytes;
                    true
                });
            }
        })
        .await;
    if result.is_ok() {
        job.resume.lock().unwrap().partial = None;
    }
    result.map(drop)
}
