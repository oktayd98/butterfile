//! Drags remote files to Windows Explorer without downloading them to disk first.
//!
//! The macOS counterpart (`NSFilePromiseProvider`) is not written yet.

use std::sync::Arc;

use butterfile_core::Entry;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::{PreparedDrag, prepare};

/// A dragged file or folder.
#[derive(Debug, Clone)]
pub struct DragFile {
    pub remote: String,
    pub entry: Entry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DragEvent {
    /// The target asked for the file list. Folders are scanned at this moment.
    Described { items: usize, millis: u64 },
    /// The target is reading the content of a file.
    Read { remote: String, position: u64, size: u64 },
    Failed { remote: String, message: String },
    /// An asynchronous target (Explorer) finished copying.
    Finished { ok: bool },
}

pub type OnEvent = Arc<dyn Fn(DragEvent) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// Dropped, and copying is finished.
    Copied,
    /// Dropped; the target keeps reading in the background and [`DragEvent::Finished`] reports the
    /// result.
    Copying,
    /// Escape was pressed or the target did not accept the drop.
    Cancelled,
}
