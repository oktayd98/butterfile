use std::sync::Arc;

use butterfile_core::{Entry, EntryKind, join_remote};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::session::{Answer, App, Failure};

fn failed(error: impl std::fmt::Display) -> Failure {
    Failure::new("failed", error.to_string())
}

/// Progress of the file that goes to Explorer or Finder. It cannot be stopped from here.
#[derive(Clone, Default, Serialize)]
struct DragProgress {
    id: u64,
    server: String,
    remote: Option<String>,
    done: u64,
    total: u64,
    message: Option<String>,
    finished: Option<bool>,
}

#[derive(Deserialize)]
pub struct Dragged {
    name: String,
    is_dir: bool,
    size: u64,
    modified: u32,
}

/// Drags the selected remote items to Explorer or Finder. Must be called while the mouse button is down.
#[tauri::command]
pub async fn start_drag(
    handle: AppHandle,
    app: State<'_, App>,
    server: String,
    from: String,
    items: Vec<Dragged>,
) -> Answer<()> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        use butterfile_dragout::{DragEvent, DragFile, prepare};

        let storage = app.session(&server)?.storage.clone();
        let files = items
            .into_iter()
            .map(|item| DragFile {
                remote: join_remote(&from, &item.name),
                entry: Entry {
                    name: item.name,
                    kind: if item.is_dir { EntryKind::Dir } else { EntryKind::File },
                    size: item.size,
                    modified: Some(item.modified),
                    owner: "".into(),
                    group: "".into(),
                    mode: 0,
                },
            })
            .collect();
        let id = app.next();
        let events = handle.clone();
        let last_read = std::sync::Mutex::new(None::<std::time::Instant>);
        let on_event = Arc::new(move |event: DragEvent| {
            let mut progress = DragProgress { id, server: server.clone(), ..Default::default() };
            let drags = &events.state::<App>().drags;
            match event {
                DragEvent::Described { .. } => return,
                DragEvent::Read { remote, position, size } => {
                    drags.lock().unwrap().insert(id);
                    // Reported at most ten times a second; the end of a file is always reported.
                    let mut last = last_read.lock().unwrap();
                    if position < size && last.is_some_and(|at| at.elapsed().as_millis() < 100) {
                        return;
                    }
                    *last = Some(std::time::Instant::now());
                    (progress.remote, progress.done, progress.total) = (Some(remote), position, size);
                }
                DragEvent::Failed { remote, message } => {
                    drags.lock().unwrap().remove(&id);
                    (progress.remote, progress.message) = (Some(remote), Some(message));
                }
                DragEvent::Finished { ok } => {
                    drags.lock().unwrap().remove(&id);
                    progress.finished = Some(ok);
                }
            }
            let _ = events.emit("drag-out", progress);
        });
        let drag = prepare(storage, files, on_event).await.map_err(failed)?;
        let (tx, rx) = tokio::sync::oneshot::channel();
        #[cfg(windows)]
        let run = move || drag.run();
        #[cfg(target_os = "macos")]
        let run = {
            let window = handle.get_webview_window("main").ok_or_else(|| failed("the window is closed"))?;
            move || {
                let view = window.ns_view().map_err(|e| e.to_string())?;
                // Alive as long as the window, and this runs on the main thread.
                drag.run(unsafe { &*view.cast() }).map_err(str::to_owned)
            }
        };
        handle.run_on_main_thread(move || drop(tx.send(run()))).map_err(failed)?;
        let outcome = rx.await.map_err(failed)?.map_err(failed)?;
        // On macOS the drag has only started by now.
        #[cfg(target_os = "macos")]
        let outcome = outcome.await.map_err(failed)?;
        let _ = outcome;
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (handle, app, server, from);
        let _ = items.iter().map(|i| (&i.name, i.is_dir, i.size, i.modified)).count();
        Err(Failure::new("failed", "dragging out of the app is not available on this system yet"))
    }
}
