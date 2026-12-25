use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use butterfile_core::{Error, Terminal};
use tauri::{
    AppHandle, Manager, State,
    ipc::{Channel, InvokeResponseBody},
};
use tokio::sync::Notify;

use crate::session::{Answer, App};

/// Reading from the shell pauses when the output not yet drawn by the UI exceeds this limit.
const UNDRAWN: usize = 512 * 1024;

pub struct OpenTerminal {
    shell: Terminal,
    undrawn: AtomicUsize,
    drawn: Notify,
}

/// Output goes through the `output` channel as raw bytes; an empty chunk means the shell closed.
#[tauri::command]
pub async fn open_terminal(
    handle: AppHandle,
    app: State<'_, App>,
    server: String,
    columns: u32,
    rows: u32,
    output: Channel<InvokeResponseBody>,
) -> Answer<u64> {
    let session = app.session(&server)?;
    let connection = session.connection.as_ref().ok_or(Error::TerminalDenied)?;
    let (shell, mut from_shell) = connection.open_terminal(columns, rows).await?;
    let id = app.next();
    let terminal =
        Arc::new(OpenTerminal { shell, undrawn: AtomicUsize::new(0), drawn: Notify::new() });
    app.terminals.lock().unwrap().insert(id, terminal.clone());

    tauri::async_runtime::spawn(async move {
        while let Some(bytes) = from_shell.next().await {
            terminal.undrawn.fetch_add(bytes.len(), Ordering::AcqRel);
            if output.send(InvokeResponseBody::Raw(bytes.into())).is_err() {
                break;
            }
            while terminal.undrawn.load(Ordering::Acquire) > UNDRAWN {
                terminal.drawn.notified().await;
            }
        }
        let _ = output.send(InvokeResponseBody::Raw(Vec::new()));
        handle.state::<App>().terminals.lock().unwrap().remove(&id);
    });
    Ok(id)
}

fn find(app: &App, id: u64) -> Option<Arc<OpenTerminal>> {
    app.terminals.lock().unwrap().get(&id).cloned()
}

#[tauri::command]
pub async fn write_terminal(app: State<'_, App>, id: u64, data: String) -> Answer<()> {
    if let Some(terminal) = find(&app, id) {
        terminal.shell.write(data).await?;
    }
    Ok(())
}

#[tauri::command]
pub async fn resize_terminal(app: State<'_, App>, id: u64, columns: u32, rows: u32) -> Answer<()> {
    if let Some(terminal) = find(&app, id) {
        terminal.shell.resize(columns, rows).await?;
    }
    Ok(())
}

#[tauri::command]
pub fn ack_terminal(app: State<'_, App>, id: u64, bytes: usize) {
    if let Some(terminal) = find(&app, id) {
        terminal.undrawn.fetch_sub(bytes, Ordering::AcqRel);
        terminal.drawn.notify_one();
    }
}

#[tauri::command]
pub async fn close_terminal(app: State<'_, App>, id: u64) -> Answer<()> {
    let terminal = app.terminals.lock().unwrap().remove(&id);
    if let Some(terminal) = terminal {
        let _ = terminal.shell.close().await;
        // Also end a read that is waiting for the UI to draw.
        terminal.undrawn.store(0, Ordering::Release);
        terminal.drawn.notify_one();
    }
    Ok(())
}
