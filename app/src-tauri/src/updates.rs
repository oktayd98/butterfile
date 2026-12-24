//! Finds a newer release on GitHub, downloads it in the background and installs it when the app
//! closes, so that open connections and transfers are never cut off without asking. A download is
//! used only if it carries the project's signature.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::session::{Answer, App, Failure};

const FIRST_CHECK: Duration = Duration::from_secs(5);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// A slow download may take long, but not without receiving anything.
const NETWORK_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Default, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
enum Phase {
    #[default]
    Unknown,
    Checking,
    UpToDate,
    Downloading { version: String, done: u64, total: Option<u64> },
    Ready { version: String },
    Failed { message: String },
}

#[derive(Default)]
pub struct Updates {
    phase: Mutex<Phase>,
    ready: Mutex<Option<(Update, Vec<u8>)>>,
    /// Held while checking and downloading.
    busy: tokio::sync::Mutex<()>,
}

#[derive(Serialize)]
pub struct UpdateState {
    version: String,
    automatic: bool,
    phase: Phase,
}

/// Off when the settings cannot be read: the user may have turned it off.
fn automatic(app: &AppHandle) -> bool {
    app.state::<App>().store().is_ok_and(|store| !store.get().updates_off)
}

fn show(app: &AppHandle, phase: Phase) {
    *app.state::<Updates>().phase.lock().unwrap() = phase.clone();
    let _ = app.emit("update", phase);
}

/// Starts the regular checks. The demo and development builds are never replaced.
pub fn start(app: &AppHandle) {
    if cfg!(any(debug_assertions, feature = "demo-server")) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            if automatic(&app) {
                fetch(&app).await;
            }
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
}

async fn fetch(app: &AppHandle) {
    let updates = app.state::<Updates>();
    let Ok(_busy) = updates.busy.try_lock() else {
        return;
    };
    let waiting = updates.ready.lock().unwrap().as_ref().map(|(update, _)| update.version.clone());
    if waiting.is_none() {
        show(app, Phase::Checking);
    }
    let result = download(app, waiting.as_deref()).await;
    let ready = updates.ready.lock().unwrap().as_ref().map(|(update, _)| update.version.clone());
    show(app, match (result, ready) {
        // A failed check does not take away an update that is already here.
        (_, Some(version)) => Phase::Ready { version },
        (Ok(()), None) => Phase::UpToDate,
        (Err(error), None) => Phase::Failed { message: error.to_string() },
    });
}

/// `waiting`: the version that is downloaded already.
async fn download(app: &AppHandle, waiting: Option<&str>) -> tauri_plugin_updater::Result<()> {
    let updater = app
        .updater_builder()
        .configure_client(|client| client.connect_timeout(NETWORK_TIMEOUT).read_timeout(NETWORK_TIMEOUT))
        .build()?;
    let Some(update) = updater.check().await? else {
        return Ok(());
    };
    if waiting == Some(update.version.as_str()) {
        return Ok(());
    }
    let (mut done, mut shown) = (0, None::<Instant>);
    let progress = |bytes: usize, total| {
        done += bytes as u64;
        if waiting.is_none() && shown.is_none_or(|at| at.elapsed() > Duration::from_millis(100)) {
            shown = Some(Instant::now());
            show(app, Phase::Downloading { version: update.version.clone(), done, total });
        }
    };
    let bytes = update.download(progress, || {}).await?;
    *app.state::<Updates>().ready.lock().unwrap() = Some((update, bytes));
    Ok(())
}

/// Called when the app closes. On Windows a silent installer takes over and this does not return.
pub fn install_on_exit(app: &AppHandle) {
    if !automatic(app) {
        return;
    }
    if let Some((update, bytes)) = app.state::<Updates>().ready.lock().unwrap().take() {
        let _ = update.restart_after_install(false).install(bytes);
    }
}

#[tauri::command]
pub fn update_state(handle: AppHandle, updates: State<'_, Updates>) -> UpdateState {
    UpdateState {
        version: handle.package_info().version.to_string(),
        automatic: automatic(&handle),
        phase: updates.phase.lock().unwrap().clone(),
    }
}

#[tauri::command]
pub async fn set_automatic_updates(handle: AppHandle, app: State<'_, App>, on: bool) -> Answer<()> {
    app.store()?.update(|settings| {
        settings.updates_off = !on;
        Ok(())
    })?;
    if on && !cfg!(any(debug_assertions, feature = "demo-server")) {
        tauri::async_runtime::spawn(async move { fetch(&handle).await });
    }
    Ok(())
}

#[tauri::command]
pub async fn check_for_updates(handle: AppHandle) {
    fetch(&handle).await;
}

/// Installs the downloaded update now and opens the app again.
#[tauri::command]
pub async fn restart_to_update(handle: AppHandle, updates: State<'_, Updates>) -> Answer<()> {
    // The user has agreed to stop what is running.
    handle.state::<App>().transfers.stop_all().await;
    // Kept until it worked, so that it can be tried again.
    let ready = updates.ready.lock().unwrap().clone();
    let (update, bytes) = ready.ok_or_else(|| Failure::new("failed", "no update is ready"))?;
    let installed = tauri::async_runtime::spawn_blocking(move || update.install(bytes)).await;
    installed.map_err(|e| Failure::new("failed", e.to_string()))?.map_err(|e| Failure::new("failed", e.to_string()))?;
    updates.ready.lock().unwrap().take();
    handle.restart()
}
