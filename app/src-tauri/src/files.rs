//! Files of a server that are open in windows of their own. Each window can reach only its file.
//!
//! Text is read and written as a whole. Pictures and media are streamed to the page through the
//! `remote` protocol, so that a video plays without being downloaded first.

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use butterfile_core::{Entry, EntryKind, Error, RemoteFile};
use serde::Serialize;
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window, WindowEvent,
    http::{Request, Response, StatusCode, header},
    ipc::{self, InvokeBody},
};

use crate::{
    commands::connect,
    session::{Answer, App, Failure, Session},
    theme,
};

const MB: u64 = 1024 * 1024;
const TEXT_LIMIT: u64 = 20 * MB;
const IMAGE_LIMIT: u64 = 100 * MB;
/// The player asks for "everything from here on"; it gets this much and asks again.
const PIECE: u64 = 2 * MB;

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Text,
    Image,
    Media,
}

/// Size and time of the last change.
type Stamp = (u64, Option<u32>);

struct OpenFile {
    server: String,
    path: String,
    kind: Kind,
    mime: &'static str,
    /// There are changes that are not saved.
    dirty: AtomicBool,
    /// As of the last read or save, to notice changes made by others. `None` after a
    /// failed save: what is on the server then is our own unfinished file.
    stamp: Mutex<Option<Stamp>>,
    stream: tokio::sync::Mutex<Option<Stream>>,
}

struct Stream {
    file: RemoteFile,
    at: u64,
    size: u64,
}

#[derive(Default)]
pub struct Files {
    /// Keyed by window label.
    open: Mutex<HashMap<String, Arc<OpenFile>>>,
    /// The main window closes once no file has unsaved changes.
    quitting: AtomicBool,
    /// The user has agreed to stop what is running, even if a server no longer answers.
    stopping: AtomicBool,
}

impl Files {
    fn get(&self, label: &str) -> Answer<Arc<OpenFile>> {
        let open = self.open.lock().unwrap();
        open.get(label).cloned().ok_or_else(|| Failure::new("failed", "this window has no file"))
    }
}

fn name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn kind_of(path: &str) -> (Kind, &'static str) {
    let name = name(path).to_lowercase();
    let image = |mime| (Kind::Image, mime);
    let media = |mime| (Kind::Media, mime);
    match name.rsplit_once('.').map_or("", |(_, extension)| extension) {
        "png" => image("image/png"),
        "jpg" | "jpeg" => image("image/jpeg"),
        "gif" => image("image/gif"),
        "webp" => image("image/webp"),
        "avif" => image("image/avif"),
        "bmp" => image("image/bmp"),
        "ico" => image("image/x-icon"),
        "svg" => image("image/svg+xml"),
        "mp4" | "m4v" | "mov" => media("video/mp4"),
        "webm" | "mkv" => media("video/webm"),
        "ogv" => media("video/ogg"),
        "mp3" => media("audio/mpeg"),
        "m4a" => media("audio/mp4"),
        "ogg" | "opus" => media("audio/ogg"),
        "wav" => media("audio/wav"),
        "flac" => media("audio/flac"),
        _ => (Kind::Text, "text/plain"),
    }
}

fn stamp(entry: &Entry) -> Stamp {
    (entry.size, entry.modified)
}

#[derive(Clone, Serialize)]
struct Shown {
    server: String,
    dirty: bool,
}

/// Tells the main window which files are open: they keep the connection in use.
fn announce(app: &AppHandle) {
    let shown: Vec<Shown> = {
        let open = app.state::<Files>();
        let open = open.open.lock().unwrap();
        open.values().map(|f| Shown { server: f.server.clone(), dirty: f.dirty.load(Ordering::Relaxed) }).collect()
    };
    let _ = app.emit_to("main", "files", shown);
}

/// The window may outlive the connection, so it is opened again when needed.
async fn session(app: &AppHandle, server: &str) -> Answer<Arc<Session>> {
    if let Ok(session) = app.state::<App>().session(server) {
        return Ok(session);
    }
    connect(app.clone(), app.state::<App>(), server.to_owned()).await?;
    app.state::<App>().session(server)
}

/// Opens the file in its own window, or shows the window it is open in already. `link`: the path
/// is a symbolic link; if that leads to a folder, nothing is opened and the answer is `false`.
#[tauri::command]
pub async fn open_file(
    handle: AppHandle,
    app: State<'_, App>,
    files: State<'_, Files>,
    server: String,
    path: String,
    link: bool,
) -> Answer<bool> {
    if link && app.session(&server)?.storage.stat(&path).await?.kind == EntryKind::Dir {
        return Ok(false);
    }
    let label = {
        let mut open = files.open.lock().unwrap();
        if let Some((label, _)) = open.iter().find(|(_, f)| f.server == server && f.path == path) {
            if let Some(window) = handle.get_webview_window(label) {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
            return Ok(true);
        }
        let label = format!("file-{}", app.next());
        let (kind, mime) = kind_of(&path);
        open.insert(label.clone(), Arc::new(OpenFile {
            server,
            path: path.clone(),
            kind,
            mime,
            dirty: AtomicBool::new(false),
            stamp: Mutex::default(),
            stream: tokio::sync::Mutex::default(),
        }));
        label
    };
    let built = WebviewWindowBuilder::new(&handle, &label, WebviewUrl::default())
        .title(name(&path))
        .inner_size(960.0, 720.0)
        .min_inner_size(480.0, 320.0)
        .theme(theme::wanted(&handle))
        .background_color(theme::background(&handle))
        .build();
    if let Err(error) = built {
        files.open.lock().unwrap().remove(&label);
        return Err(Failure::new("failed", error.to_string()));
    }
    announce(&handle);
    Ok(true)
}

#[derive(Serialize)]
pub struct FileInfo {
    server: String,
    path: String,
    kind: Kind,
}

#[tauri::command]
pub fn file_info(window: WebviewWindow, app: State<'_, App>, files: State<'_, Files>) -> Answer<FileInfo> {
    let file = files.get(window.label())?;
    let server = app.store()?.get().server(&file.server).map(|s| s.name.clone()).unwrap_or_default();
    Ok(FileInfo { server, path: file.path.clone(), kind: file.kind })
}

/// The size of a picture or media file, after checking that it can be shown.
#[tauri::command]
pub async fn file_size(window: WebviewWindow, handle: AppHandle, files: State<'_, Files>) -> Answer<u64> {
    let file = files.get(window.label())?;
    let entry = session(&handle, &file.server).await?.storage.stat(&file.path).await?;
    if entry.kind != EntryKind::File {
        return Err(Error::NotAFile(file.path.clone()).into());
    }
    if file.kind == Kind::Image && entry.size > IMAGE_LIMIT {
        return Err(Error::TooLarge(IMAGE_LIMIT / MB).into());
    }
    *file.stream.lock().await = None;
    Ok(entry.size)
}

#[tauri::command]
pub async fn read_file(window: WebviewWindow, handle: AppHandle, files: State<'_, Files>) -> Answer<ipc::Response> {
    let file = files.get(window.label())?;
    let storage = session(&handle, &file.server).await?.storage.clone();
    let entry = storage.stat(&file.path).await?;
    // Reading a device or a pipe may never end.
    if entry.kind != EntryKind::File {
        return Err(Error::NotAFile(file.path.clone()).into());
    }
    let content = storage.read(&file.path, TEXT_LIMIT).await?;
    *file.stamp.lock().unwrap() = Some(stamp(&entry));
    Ok(ipc::Response::new(content))
}

#[derive(Clone, Serialize)]
struct Saved {
    server: String,
    path: String,
}

/// The body is the new content. Fails with `changed` if someone else changed or deleted the file
/// since it was read, unless the `overwrite` header is set.
#[tauri::command]
pub async fn write_file(
    window: WebviewWindow,
    handle: AppHandle,
    files: State<'_, Files>,
    request: ipc::Request<'_>,
) -> Answer<()> {
    let file = files.get(window.label())?;
    let content = match request.body() {
        InvokeBody::Raw(bytes) => bytes.clone(),
        InvokeBody::Json(value) => {
            serde_json::from_value(value.clone()).map_err(|e| Failure::new("failed", e.to_string()))?
        }
    };
    let storage = session(&handle, &file.server).await?.storage.clone();
    let before = *file.stamp.lock().unwrap();
    if let (Some(before), false) = (before, request.headers().contains_key("overwrite")) {
        match storage.stat(&file.path).await {
            Ok(now) if stamp(&now) == before => {}
            Ok(_) => {
                return Err(Failure::new("changed", "the file has changed on the server"));
            }
            Err(Error::NotFound(_)) => {
                return Err(Failure::new("changed", "the file is no longer on the server"));
            }
            Err(error) => return Err(error.into()),
        }
    }
    *file.stamp.lock().unwrap() = None;
    storage.write(&file.path, &content).await?;
    *file.stamp.lock().unwrap() = storage.stat(&file.path).await.ok().map(|now| stamp(&now));
    let _ = handle.emit_to("main", "saved", Saved { server: file.server.clone(), path: file.path.clone() });
    Ok(())
}

#[tauri::command]
pub fn mark_file(window: WebviewWindow, handle: AppHandle, files: State<'_, Files>, dirty: bool) -> Answer<()> {
    let file = files.get(window.label())?;
    file.dirty.store(dirty, Ordering::Relaxed);
    let _ = window.set_title(&format!("{}{}", if dirty { "● " } else { "" }, name(&file.path)));
    announce(&handle);
    Ok(())
}

/// Closes the window without asking about changes.
#[tauri::command]
pub fn close_file(window: WebviewWindow) {
    let _ = window.destroy();
}

/// The user decided not to close the window, so the app does not close either.
#[tauri::command]
pub fn keep_file(files: State<'_, Files>) {
    files.quitting.store(false, Ordering::Relaxed);
    files.stopping.store(false, Ordering::Relaxed);
}

/// Unsaved changes are never lost by closing a window, and running transfers are never cut off: the
/// page asks first.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let app = window.app_handle();
    let files = app.state::<Files>();
    let dirty = |file: &OpenFile| file.dirty.load(Ordering::Relaxed);
    match event {
        WindowEvent::CloseRequested { api, .. } if window.label() == "main" => {
            let open: Vec<_> =
                files.open.lock().unwrap().iter().map(|(l, f)| (l.clone(), dirty(f))).collect();
            let unsaved = open.iter().any(|(_, dirty)| *dirty);
            files.quitting.store(unsaved, Ordering::Relaxed);
            if unsaved {
                api.prevent_close();
            } else if app.state::<App>().running() > 0 && !files.stopping.load(Ordering::Relaxed) {
                api.prevent_close();
                let _ = window.unminimize();
                let _ = window.set_focus();
                let _ = app.emit_to("main", "ask-close", app.state::<App>().running());
                return;
            }
            for (label, dirty) in open {
                let Some(window) = app.get_webview_window(&label) else {
                    continue;
                };
                if dirty {
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                    let _ = app.emit_to(&label, "ask-close", ());
                } else if !unsaved {
                    let _ = window.destroy();
                }
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            if files.get(window.label()).is_ok_and(|file| dirty(&file)) {
                api.prevent_close();
                let _ = app.emit_to(window.label(), "ask-close", ());
            }
        }
        WindowEvent::Destroyed => {
            let unsaved = {
                let mut open = files.open.lock().unwrap();
                if open.remove(window.label()).is_none() {
                    return;
                }
                open.values().any(|file| dirty(file))
            };
            announce(app);
            if !unsaved && files.quitting.swap(false, Ordering::Relaxed) {
                close_main(app);
            }
        }
        _ => {}
    }
}

/// Closes the app without asking about running transfers again.
pub fn close_stopped(app: &AppHandle) {
    app.state::<Files>().stopping.store(true, Ordering::Relaxed);
    close_main(app);
}

pub fn close_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.close();
    }
}

/// Answers the page's requests for its picture or media file.
pub async fn serve(app: AppHandle, label: String, request: Request<Vec<u8>>) -> Response<Vec<u8>> {
    let range = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok()).and_then(parse_range);
    let answer = Response::builder().header(header::CACHE_CONTROL, "no-store");
    match read_piece(&app, &label, range).await {
        Ok(Some(piece)) => {
            let answer = answer.header(header::CONTENT_TYPE, piece.mime).header(header::ACCEPT_RANGES, "bytes");
            let answer = if range.is_some() {
                let last = piece.from + piece.bytes.len() as u64 - 1;
                answer
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_RANGE, format!("bytes {}-{last}/{}", piece.from, piece.size))
            } else {
                answer
            };
            answer.body(piece.bytes)
        }
        Ok(None) => answer.status(StatusCode::RANGE_NOT_SATISFIABLE).body(Vec::new()),
        Err(_) => answer.status(StatusCode::BAD_GATEWAY).body(Vec::new()),
    }
    .expect("the headers are valid")
}

/// First and last byte. Ranges counted from the end are not used by the players.
fn parse_range(value: &str) -> Option<(u64, Option<u64>)> {
    let (first, last) = value.strip_prefix("bytes=")?.split_once('-')?;
    Some((first.parse().ok()?, last.parse().ok()))
}

struct Piece {
    mime: &'static str,
    from: u64,
    size: u64,
    bytes: Vec<u8>,
}

/// `None`: the range starts after the end of the file.
async fn read_piece(app: &AppHandle, label: &str, range: Option<(u64, Option<u64>)>) -> Answer<Option<Piece>> {
    let file = app.state::<Files>().get(label)?;
    let mut stream = file.stream.lock().await;
    // Taken out, so that a failed read opens the file again next time.
    let mut source = match stream.take() {
        Some(source) => source,
        None => {
            let storage = session(app, &file.server).await?.storage.clone();
            let size = storage.stat(&file.path).await?.size;
            Stream { file: storage.open_read(&file.path).await?, at: 0, size }
        }
    };
    let size = source.size;
    let (from, length) = match range {
        Some((from, _)) if from >= size => {
            *stream = Some(source);
            return Ok(None);
        }
        Some((from, last)) => (from, (last.map_or(size, |last| last.saturating_add(1).min(size))).saturating_sub(from).min(PIECE)),
        None if size > IMAGE_LIMIT => return Err(Error::TooLarge(IMAGE_LIMIT / MB).into()),
        None => (0, size),
    };
    if source.at != from {
        source.file.seek(from).await?;
    }
    let mut bytes = vec![0; length as usize];
    let read = source.file.read(&mut bytes).await?;
    if read == 0 && length > 0 {
        return Err(Failure::new("failed", "the file became shorter"));
    }
    bytes.truncate(read);
    source.at = from + read as u64;
    *stream = Some(source);
    Ok(Some(Piece { mime: file.mime, from, size, bytes }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert_eq!(parse_range("bytes=0-"), Some((0, None)));
        assert_eq!(parse_range("bytes=5-9"), Some((5, Some(9))));
        assert_eq!(parse_range("bytes=-9"), None);
        assert_eq!(parse_range("lines=1-2"), None);
    }

    #[test]
    fn kinds() {
        assert!(kind_of("/a.b/Photo.JPG") == (Kind::Image, "image/jpeg"));
        assert!(kind_of("/a.png/Makefile").0 == Kind::Text);
        assert!(kind_of("/film.mp4").0 == Kind::Media);
    }
}
