use std::sync::Arc;

use butterfile_core::{Entry, EntryKind, join_remote};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::session::{Answer, App, Failure};

fn failed(error: impl std::fmt::Display) -> Failure {
    Failure::new("failed", error.to_string())
}

/// Progress of the file Explorer is reading. Explorer does the work; it cannot be stopped from
/// here.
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

/// Drags the selected remote items to Explorer. Must be called while the mouse button is down.
#[tauri::command]
pub async fn start_drag(
    handle: AppHandle,
    app: State<'_, App>,
    server: String,
    from: String,
    items: Vec<Dragged>,
) -> Answer<()> {
    #[cfg(windows)]
    {
        use butterfile_dragout::{DragEvent, DragFile, prepare};

        let sftp = app.session(&server)?.sftp.clone();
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
            match event {
                DragEvent::Described { .. } => return,
                DragEvent::Read { remote, position, size } => {
                    // Reported at most ten times a second; the end of a file is always reported.
                    let mut last = last_read.lock().unwrap();
                    if position < size && last.is_some_and(|at| at.elapsed().as_millis() < 100) {
                        return;
                    }
                    *last = Some(std::time::Instant::now());
                    (progress.remote, progress.done, progress.total) = (Some(remote), position, size);
                }
                DragEvent::Failed { remote, message } => {
                    (progress.remote, progress.message) = (Some(remote), Some(message));
                }
                DragEvent::Finished { ok } => progress.finished = Some(ok),
            }
            let _ = events.emit("drag-out", progress);
        });
        let drag = prepare(sftp, files, on_event).await.map_err(failed)?;
        let (tx, rx) = tokio::sync::oneshot::channel();
        handle.run_on_main_thread(move || drop(tx.send(drag.run()))).map_err(failed)?;
        rx.await.map_err(failed)?.map_err(failed)?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (handle, app, server, from);
        let _ = items.iter().map(|i| (&i.name, i.is_dir, i.size, i.modified)).count();
        Err(Failure::new("failed", "dragging out of the app is not available on this system yet"))
    }
}
