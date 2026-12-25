use std::{
    collections::HashMap,
    future::Future,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};

use butterfile_core::{
    Auth, ConnectOptions, Connection, Entry, EntryKind, Error, Group, HostKey, Login, LoginPrompts,
    LoginQuestion, OnConflict, S3, S3Options, Secret, Server, Settings, StoredHostKeys, child_path, join_remote, list_local,
    local_roots, new_id, private_keys, sort_key, typed_path,
};
use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, State,
    ipc::{Channel, Response},
};
use tokio::sync::oneshot;

use crate::session::{Answer, App, Failure, Session};

#[tauri::command]
pub fn load_settings(app: State<'_, App>) -> Answer<Servers> {
    Ok(Servers::from(&app.store()?.get()))
}

/// The server list as the UI shows it.
#[derive(Serialize)]
pub struct Servers {
    groups: Vec<Group>,
    /// Servers that are in no group.
    ungrouped: Vec<Server>,
}

impl From<&Settings> for Servers {
    fn from(settings: &Settings) -> Self {
        Self { groups: settings.groups.clone(), ungrouped: settings.servers.clone() }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerForm {
    /// Adds a new server when empty.
    id: Option<String>,
    name: String,
    host: String,
    port: u16,
    user: String,
    login: Login,
    /// When left empty while editing, the saved password is kept.
    secret: Option<String>,
    /// Neither this nor `new_group`: the server is in no group.
    group: Option<String>,
    new_group: Option<NewGroup>,
}

#[derive(Deserialize)]
pub struct NewGroup {
    name: String,
    color: String,
}

#[derive(Serialize)]
pub struct Saved {
    id: String,
    #[serde(flatten)]
    servers: Servers,
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, Error> + Send + 'static) -> Answer<T> {
    let result = tauri::async_runtime::spawn_blocking(work).await;
    Ok(result.map_err(|e| Failure::new("failed", e.to_string()))??)
}

#[tauri::command]
pub async fn save_server(app: State<'_, App>, form: ServerForm) -> Answer<Saved> {
    let store = app.store()?.clone();
    let vault = app.vault.clone();
    blocking(move || {
        let before = form.id.as_ref().and_then(|id| store.get().server(id).cloned());
        let id = form.id.unwrap_or_else(new_id);
        // A secret that belongs to another kind of login must not be used for the new one.
        let same_login = before.is_some_and(|b| match (&b.login, &form.login) {
            (Login::S3 { .. }, Login::S3 { .. }) => b.user == form.user,
            (old, new) => old == new,
        });
        match form.secret.filter(|s| !s.is_empty()) {
            Some(secret) => vault.set(&id, Secret::new(secret))?,
            None if !same_login => vault.delete(&id)?,
            None => {}
        }
        let server = Server {
            id: id.clone(),
            name: form.name,
            host: form.host,
            port: form.port,
            user: form.user,
            login: form.login,
        };
        let servers = store.update(|settings| {
            let group = form.new_group.map(|new| {
                let id = new_id();
                let (name, color) = (new.name, new.color);
                settings.groups.push(Group { id: id.clone(), name, color, open: true, servers: Vec::new() });
                id
            });
            settings.put_server(server, group.or(form.group).as_deref())?;
            Ok(Servers::from(&*settings))
        })?;
        Ok(Saved { id, servers })
    })
    .await
}

/// Deletes the server and its password in the vault.
#[tauri::command]
pub async fn delete_server(app: State<'_, App>, id: String) -> Answer<Servers> {
    app.sessions.lock().unwrap().remove(&id);
    let store = app.store()?.clone();
    let vault = app.vault.clone();
    blocking(move || {
        vault.delete(&id)?;
        store.update(|settings| {
            settings.remove_server(&id);
            Ok(Servers::from(&*settings))
        })
    })
    .await
}

/// Puts a server in a group, or takes it out of its group.
#[tauri::command]
pub async fn move_server(app: State<'_, App>, id: String, group: Option<String>) -> Answer<Servers> {
    let store = app.store()?.clone();
    blocking(move || {
        store.update(|settings| {
            let server = settings.server(&id).cloned();
            let server = server.ok_or_else(|| Error::Settings("server not found".into()))?;
            settings.put_server(server, group.as_deref())?;
            Ok(Servers::from(&*settings))
        })
    })
    .await
}

/// Adds a group when `id` is empty, otherwise changes it. `servers`: everything that belongs to it.
#[tauri::command]
pub async fn save_group(
    app: State<'_, App>,
    id: Option<String>,
    name: String,
    color: String,
    servers: Vec<String>,
) -> Answer<Servers> {
    let store = app.store()?.clone();
    blocking(move || {
        store.update(|settings| {
            settings.put_group(&id.unwrap_or_else(new_id), name, color, &servers)?;
            Ok(Servers::from(&*settings))
        })
    })
    .await
}

#[tauri::command]
pub async fn move_group(app: State<'_, App>, id: String, down: bool) -> Answer<Servers> {
    let store = app.store()?.clone();
    blocking(move || {
        store.update(|settings| {
            settings.move_group(&id, down);
            Ok(Servers::from(&*settings))
        })
    })
    .await
}

/// The servers in the group are kept.
#[tauri::command]
pub async fn delete_group(app: State<'_, App>, id: String) -> Answer<Servers> {
    let store = app.store()?.clone();
    blocking(move || {
        store.update(|settings| {
            settings.remove_group(&id);
            Ok(Servers::from(&*settings))
        })
    })
    .await
}

#[tauri::command]
pub async fn set_group_open(app: State<'_, App>, id: String, open: bool) -> Answer<()> {
    let store = app.store()?.clone();
    blocking(move || {
        store.update(|settings| {
            if let Some(group) = settings.groups.iter_mut().find(|g| g.id == id) {
                group.open = open;
            }
            Ok(())
        })
    })
    .await
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct HostKeyQuestion {
    question: u64,
    server: String,
    host: String,
    port: u16,
    algorithm: String,
    fingerprint: String,
}

/// Passes the question to the UI and waits for the answer. If the UI closes without answering, the
/// answer is no.
async fn ask(handle: AppHandle, server: String, key: HostKey) -> bool {
    let app = handle.state::<App>();
    let question = app.next();
    let (tx, rx) = oneshot::channel();
    app.questions.lock().unwrap().insert(question, tx);
    let asked = handle.emit(
        "host-key",
        HostKeyQuestion {
            question,
            server,
            host: key.host,
            port: key.port,
            algorithm: key.algorithm,
            fingerprint: key.fingerprint,
        },
    );
    asked.is_ok() && rx.await.unwrap_or(false)
}

#[derive(Clone, Serialize)]
struct Prompt {
    text: String,
    echo: bool,
}

#[derive(Clone, Serialize)]
struct LoginAsked {
    question: u64,
    server: String,
    title: String,
    instructions: String,
    prompts: Vec<Prompt>,
}

/// Passes the server's questions during a login to the UI.
struct Asker {
    handle: AppHandle,
    server: String,
}

/// Takes the question off the screen if nobody waits for the answer any longer.
struct Asked<'a>(&'a AppHandle, u64);

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        self.0.state::<App>().login_questions.lock().unwrap().remove(&self.1);
        let _ = self.0.emit_to("main", "login-question-closed", self.1);
    }
}

impl LoginPrompts for Asker {
    fn ask<'a>(
        &'a self,
        asked: &'a LoginQuestion,
    ) -> Pin<Box<dyn Future<Output = Option<Vec<Secret>>> + Send + 'a>> {
        Box::pin(async move {
            let app = self.handle.state::<App>();
            let question = app.next();
            let (tx, rx) = oneshot::channel();
            app.login_questions.lock().unwrap().insert(question, tx);
            let _asked = Asked(&self.handle, question);
            let prompts =
                asked.prompts.iter().map(|p| Prompt { text: p.text.clone(), echo: p.echo }).collect();
            let (title, instructions) = (asked.title.clone(), asked.instructions.clone());
            let shown = LoginAsked { question, server: self.server.clone(), title, instructions, prompts };
            self.handle.emit_to("main", "login-question", shown).ok()?;
            rx.await.ok()
        })
    }
}

/// `answers`: one for each prompt, or `None` if the user gave up. They are used once and not saved.
#[tauri::command]
pub fn answer_login(app: State<'_, App>, question: u64, answers: Option<Vec<String>>) {
    let waiting = app.login_questions.lock().unwrap().remove(&question);
    if let (Some(waiting), Some(answers)) = (waiting, answers) {
        let _ = waiting.send(answers.into_iter().map(Secret::new).collect());
    }
}

/// Stops everything that is running, without leaving unfinished files, and closes the app.
#[tauri::command]
pub async fn stop_and_close(handle: AppHandle, app: State<'_, App>) -> Answer<()> {
    app.transfers.stop_all().await;
    crate::files::close_stopped(&handle);
    Ok(())
}

#[tauri::command]
pub fn answer_host_key(app: State<'_, App>, question: u64, accept: bool) {
    if let Some(answer) = app.questions.lock().unwrap().remove(&question) {
        let _ = answer.send(accept);
    }
}

#[tauri::command]
pub async fn trust_changed_key(app: State<'_, App>, server: String, fingerprint: String) -> Answer<()> {
    let store = app.store()?.clone();
    blocking(move || match store.get().server(&server) {
        Some(server) => store.trust(&server.host, server.port, &fingerprint),
        None => Err(Error::Settings("server not found".into())),
    })
    .await
}

fn expand_home(handle: &AppHandle, path: &str) -> PathBuf {
    match (path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")), handle.path().home_dir()) {
        (Some(rest), Ok(home)) => home.join(rest),
        _ => path.into(),
    }
}

/// Connects and returns the account's home folder. Reuses the connection if one is open.
#[tauri::command]
pub async fn connect(handle: AppHandle, app: State<'_, App>, server: String) -> Answer<String> {
    if let Ok(session) = app.session(&server) {
        return Ok(session.home.clone());
    }
    let store = app.store()?.clone();
    let saved =
        store.get().server(&server).cloned().ok_or_else(|| Failure::new("settings", "server not found"))?;
    let vault = app.vault.clone();
    let id = server.clone();
    let secret = blocking(move || vault.get(&id)).await?;
    let missing = |what| move || Failure::new("auth", format!("no {what} is saved for this server"));
    let auth = match saved.login {
        Login::S3 { region, bucket } => {
            let secret = secret.ok_or_else(missing("secret key"))?;
            let options = S3Options { endpoint: saved.host, region, bucket, key_id: saved.user, secret };
            let s3 = S3::connect(options).await?;
            let home = s3.home();
            // There is no connection that stays open, so there is nothing to watch.
            let session = Arc::new(Session { connection: None, storage: s3.into(), home: home.clone() });
            app.sessions.lock().unwrap().entry(server).or_insert(session);
            return Ok(home);
        }
        Login::Password => Auth::Password(secret.ok_or_else(missing("password"))?),
        Login::Key { path } => Auth::KeyFile { path: expand_home(&handle, &path), passphrase: secret },
    };
    let options = ConnectOptions { host: saved.host, port: saved.port, user: saved.user, auth };
    let policy = StoredHostKeys::new(store, {
        let (handle, server) = (handle.clone(), server.clone());
        move |key| ask(handle.clone(), server.clone(), key)
    });
    let connection = Connection::connect_with(
        options,
        Arc::new(policy),
        &Asker { handle: handle.clone(), server: server.clone() },
    )
    .await?;
    let sftp = connection.open_sftp().await?;
    let home = sftp.canonicalize(".").await?;
    let watched = connection.clone();
    let session = Arc::new(Session { connection: Some(connection), storage: sftp.into(), home: home.clone() });
    // A file window and the main window may connect again at the same time.
    let other = {
        let mut sessions = app.sessions.lock().unwrap();
        let other = sessions.get(&server).filter(|s| !s.is_closed()).cloned();
        if other.is_none() {
            sessions.insert(server.clone(), session.clone());
        }
        other
    };
    if let Some(other) = other {
        let _ = watched.disconnect().await;
        return Ok(other.home.clone());
    }

    let weak = Arc::downgrade(&session);
    drop(session);
    tauri::async_runtime::spawn(async move {
        watched.closed().await;
        let app = handle.state::<App>();
        let mut sessions = app.sessions.lock().unwrap();
        // If we closed the connection ourselves, the entry is already gone and nothing is reported.
        if sessions.get(&server).is_some_and(|s| std::ptr::eq(Arc::as_ptr(s), weak.as_ptr())) {
            sessions.remove(&server);
            drop(sessions);
            let _ = handle.emit("disconnected", server);
        }
    });
    Ok(home)
}

#[tauri::command]
pub async fn disconnect(app: State<'_, App>, server: String) -> Answer<()> {
    let session = app.sessions.lock().unwrap().remove(&server);
    if let Some(connection) = session.as_ref().and_then(|s| s.connection.as_ref()) {
        let _ = connection.disconnect().await;
    }
    Ok(())
}

/// Sent column by column, so field names are not transferred and parsed 50,000 times. Rows are
/// sorted by name, folders first.
#[derive(Default, Serialize)]
struct Listing {
    /// The folder above, for a folder on this computer; `None` at the top.
    parent: Option<PathBuf>,
    names: Vec<String>,
    kinds: Vec<u8>,
    sizes: Vec<u64>,
    modified: Vec<u32>,
    modes: Vec<u32>,
    owners: Vec<String>,
    owner_ids: Vec<u32>,
}

fn kind_code(kind: EntryKind) -> u8 {
    match kind {
        EntryKind::Dir => 0,
        EntryKind::File => 1,
        EntryKind::Symlink => 2,
        EntryKind::Other => 3,
    }
}

#[tauri::command]
pub async fn list(app: State<'_, App>, server: String, path: String) -> Answer<Response> {
    pack(app.session(&server)?.storage.list(&path).await?, None)
}

#[tauri::command]
pub async fn list_computer(path: PathBuf) -> Answer<Response> {
    let parent = path.parent().map(PathBuf::from);
    pack(blocking(move || list_local(&path)).await?, parent)
}

/// Well-known folders of this computer. The UI names them, because the names on disk are not the
/// ones Explorer and Finder show.
#[derive(Default, Serialize)]
pub struct Places {
    desktop: Option<PathBuf>,
    documents: Option<PathBuf>,
    downloads: Option<PathBuf>,
    home: Option<PathBuf>,
    roots: Vec<PathBuf>,
    separator: char,
}

#[tauri::command]
pub fn places(handle: AppHandle) -> Places {
    let (roots, separator) = (local_roots(), std::path::MAIN_SEPARATOR);
    #[cfg(feature = "demo-server")]
    if let Some(dir) = std::env::var_os("BUTTERFILE_LOCAL_DIR").map(PathBuf::from) {
        let downloads = Some(dir.join("Downloads"));
        return Places { desktop: Some(dir), downloads, roots, separator, ..Default::default() };
    }
    let paths = handle.path();
    let existing = |path: tauri::Result<PathBuf>| path.ok().filter(|p| p.is_dir());
    Places {
        desktop: existing(paths.desktop_dir()),
        documents: existing(paths.document_dir()),
        downloads: existing(paths.download_dir()),
        home: existing(paths.home_dir()),
        roots,
        separator,
    }
}

fn key_home(handle: &AppHandle) -> Answer<PathBuf> {
    #[cfg(feature = "demo-server")]
    if let Some(home) = std::env::var_os("BUTTERFILE_LOCAL_DIR") {
        return Ok(home.into());
    }
    handle.path().home_dir().map_err(|e| Failure::new("failed", e.to_string()))
}

/// Lets the user choose a key file in the file window of the operating system. `None` if it was closed.
#[tauri::command]
pub async fn browse_key(window: tauri::WebviewWindow) -> Answer<Option<String>> {
    let home = key_home(window.app_handle())?;
    let keys = home.join(".ssh");
    let start = if keys.is_dir() { keys } else { home.clone() };
    let dialog = rfd::AsyncFileDialog::new().set_parent(&window).set_title("Choose a key file").set_directory(start);
    // `.ssh` is hidden there.
    #[cfg(target_os = "macos")]
    let dialog = dialog.set_show_hidden_files(true);
    let Some(file) = dialog.pick_file().await else { return Ok(None) };
    Ok(Some(key_path(file.path(), &home)))
}

/// `chosen` as `ssh_keys` would write it. Windows hides the ending `.pub`, so the public half of a key
/// is easily chosen by mistake; the private one next to it is meant.
fn key_path(chosen: &Path, home: &Path) -> String {
    let private = chosen.with_extension("");
    let public = chosen.extension().is_some_and(|e| e.eq_ignore_ascii_case("pub"));
    let path = if public && private.is_file() { &private } else { chosen };
    match path.strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/")),
        Err(_) => path.to_string_lossy().into_owned(),
    }
}

/// Paths of the private keys in the usual folder, as the user would write them.
#[tauri::command]
pub async fn ssh_keys(handle: AppHandle) -> Answer<Vec<String>> {
    let home = key_home(&handle)?;
    blocking(move || Ok(private_keys(&home.join(".ssh")).iter().map(|name| format!("~/.ssh/{name}")).collect())).await
}

fn pack(mut entries: Vec<Entry>, parent: Option<PathBuf>) -> Answer<Response> {
    entries.sort_by_cached_key(|e| (e.kind != EntryKind::Dir, sort_key(&e.name)));

    let mut listing = Listing { parent, ..Default::default() };
    for entry in entries {
        let owner = if entry.group.is_empty() {
            entry.owner.to_string()
        } else {
            format!("{}:{}", entry.owner, entry.group)
        };
        let owner_id = listing.owners.iter().position(|o| *o == owner).unwrap_or_else(|| {
            listing.owners.push(owner);
            listing.owners.len() - 1
        });
        listing.owner_ids.push(owner_id as u32);
        listing.kinds.push(kind_code(entry.kind));
        listing.sizes.push(entry.size);
        listing.modified.push(entry.modified.unwrap_or(0));
        listing.modes.push(entry.mode);
        listing.names.push(entry.name);
    }
    serde_json::to_string(&listing).map(Response::new).map_err(|e| Failure::new("failed", e.to_string()))
}

#[derive(Default, Serialize)]
pub struct Moved {
    /// Undo moves back only what was actually moved.
    names: Vec<String>,
    failure: Option<Failure>,
    /// Files that would be overwritten. If there are any, nothing was moved yet.
    conflicts: Vec<String>,
    /// Names that cannot be overwritten because a folder is involved; nothing was moved either.
    blocked: Vec<String>,
}

/// Moves within the server. Overwrites only the files listed in `overwrite`; if the target has
/// others with the same name, it moves nothing and returns them.
#[tauri::command]
pub async fn move_entries(
    app: State<'_, App>,
    server: String,
    from: String,
    names: Vec<String>,
    to: String,
    overwrite: Vec<String>,
) -> Answer<Moved> {
    let storage = app.session(&server)?.storage.clone();
    let mut moved = Moved::default();
    // If the target cannot be listed, `rename` still refuses to overwrite.
    let there: HashMap<_, _> =
        storage.list(&to).await.unwrap_or_default().into_iter().map(|e| (e.name, e.kind)).collect();
    for name in names.iter().filter(|name| !overwrite.contains(name)) {
        let Some(kind) = there.get(name) else {
            continue;
        };
        let folder = *kind == EntryKind::Dir || storage.kind(&child_path(&from, name)?).await? == EntryKind::Dir;
        if folder { &mut moved.blocked } else { &mut moved.conflicts }.push(name.clone());
    }
    if !moved.conflicts.is_empty() || !moved.blocked.is_empty() {
        return Ok(moved);
    }
    for name in names {
        let (old, new) = (child_path(&from, &name)?, child_path(&to, &name)?);
        let result =
            if overwrite.contains(&name) { storage.replace(&old, &new).await } else { storage.rename(&old, &new).await };
        match result {
            Ok(()) => moved.names.push(name),
            Err(error) => {
                moved.failure = Some(error.into());
                break;
            }
        }
    }
    Ok(moved)
}

#[tauri::command]
pub async fn create_folder(app: State<'_, App>, server: String, path: String, name: String) -> Answer<()> {
    Ok(app.session(&server)?.storage.create_dir(&child_path(&path, &name)?).await?)
}

#[tauri::command]
pub async fn create_file(app: State<'_, App>, server: String, path: String, name: String) -> Answer<()> {
    Ok(app.session(&server)?.storage.create_file(&child_path(&path, &name)?).await?)
}

/// Where a path that the user typed leads.
#[derive(Serialize)]
pub struct Found {
    path: String,
    folder: bool,
}

/// `open`: the folder on screen, where a relative path starts.
#[tauri::command]
pub async fn find_path(app: State<'_, App>, server: String, open: String, typed: String) -> Answer<Found> {
    let session = app.session(&server)?;
    let path = typed_path(&typed, &open, &session.home);
    let folder = session.storage.stat(&path).await?.kind == EntryKind::Dir;
    Ok(Found { path, folder })
}

fn child_paths(dir: &str, names: &[String]) -> Result<Vec<String>, Error> {
    names.iter().map(|name| child_path(dir, name)).collect()
}

#[tauri::command]
pub async fn read_permissions(
    app: State<'_, App>,
    server: String,
    path: String,
    names: Vec<String>,
) -> Answer<Vec<u32>> {
    Ok(app.session(&server)?.storage.modes(&child_paths(&path, &names)?).await?)
}

#[derive(Serialize)]
pub struct Changed {
    count: usize,
    /// Why the others were not changed.
    failure: Option<Failure>,
}

/// `set` and `clear`: the permission bits to turn on and off.
#[tauri::command]
pub async fn change_permissions(
    app: State<'_, App>,
    server: String,
    path: String,
    names: Vec<String>,
    set: u32,
    clear: u32,
) -> Answer<Changed> {
    let storage = app.session(&server)?.storage.clone();
    let (count, error) = storage.change_modes(&child_paths(&path, &names)?, set, clear).await;
    Ok(Changed { count, failure: error.map(Failure::from) })
}

#[tauri::command]
pub async fn rename_entry(
    app: State<'_, App>,
    server: String,
    path: String,
    from: String,
    to: String,
) -> Answer<()> {
    Ok(app.session(&server)?.storage.rename(&child_path(&path, &from)?, &child_path(&path, &to)?).await?)
}

/// Deletes for good; the UI has already asked. Returns `false` if the user stopped it. `progress`
/// gets the number of deleted items and the total.
#[tauri::command]
pub async fn remove_entries(
    app: State<'_, App>,
    server: String,
    path: String,
    names: Vec<String>,
    progress: Channel<(u64, u64)>,
) -> Answer<bool> {
    let session = app.session(&server)?;
    let paths = child_paths(&path, &names)?;
    let (stop, stopped) = oneshot::channel();
    *app.removal.lock().unwrap() = Some(stop);

    let mut latest = (0, 0);
    let mut sent: Option<Instant> = None;
    let work = session.storage.remove(&paths, |done, total| {
        latest = (done, total);
        if sent.is_none_or(|at| at.elapsed() >= Duration::from_millis(50)) {
            sent = Some(Instant::now());
            let _ = progress.send(latest);
        }
    });
    let result = tokio::select! {
        result = work => result.map(|_| true),
        _ = stopped => Ok(false),
    };
    let _ = progress.send(latest);
    Ok(result?)
}

#[tauri::command]
pub fn stop_removal(app: State<'_, App>) {
    if let Some(stop) = app.removal.lock().unwrap().take() {
        let _ = stop.send(());
    }
}

#[tauri::command]
pub async fn upload(app: State<'_, App>, server: String, paths: Vec<PathBuf>, to: String) -> Answer<u64> {
    let storage = app.session(&server)?.storage.clone();
    Ok(app.transfers.upload(storage, &server, paths, &to))
}

#[tauri::command]
pub async fn download(
    app: State<'_, App>,
    server: String,
    from: String,
    names: Vec<String>,
    to: PathBuf,
) -> Answer<u64> {
    let storage = app.session(&server)?.storage.clone();
    let sources = names.iter().map(|name| join_remote(&from, name)).collect();
    Ok(app.transfers.download(storage, &server, sources, to))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Steer {
    Pause,
    Resume,
    Cancel,
    Forget,
}

#[tauri::command]
pub fn steer_transfer(app: State<'_, App>, id: u64, action: Steer) {
    match action {
        Steer::Pause => app.transfers.pause(id),
        Steer::Resume => app.transfers.resume(id),
        Steer::Cancel => app.transfers.cancel(id),
        Steer::Forget => drop(app.transfers.forget(id)),
    }
}

#[tauri::command]
pub async fn retry_transfer(app: State<'_, App>, id: u64, on_conflict: Option<OnConflict>) -> Answer<()> {
    if let Some(server) = app.transfers.server_of(id) {
        let storage = app.session(&server)?.storage.clone();
        app.transfers.retry(id, storage, on_conflict);
    }
    Ok(())
}
