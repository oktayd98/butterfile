use std::path::{Path, PathBuf};

use crate::{Entry, EntryKind, Error, Result};

/// Lists a folder on this computer. Hidden items are left out, as in Explorer and Finder. Blocks
/// while reading the disk; from async code, use it through `spawn_blocking`.
pub fn list_local(dir: &Path) -> Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for child in std::fs::read_dir(dir).map_err(|e| Error::local(dir, e))? {
        // An item that disappears or cannot be read must not hide the rest of the folder.
        let Ok(child) = child else { continue };
        let Ok(own) = child.metadata() else { continue };
        let name = child.file_name().to_string_lossy().into_owned();
        if is_hidden(&name, &own) {
            continue;
        }
        let meta = if own.is_symlink() { std::fs::metadata(child.path()).unwrap_or(own) } else { own };
        let kind = match meta.file_type() {
            t if t.is_dir() => EntryKind::Dir,
            t if t.is_file() => EntryKind::File,
            _ => EntryKind::Other,
        };
        let modified = meta.modified().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok());
        entries.push(Entry {
            name,
            kind,
            size: if kind == EntryKind::Dir { 0 } else { meta.len() },
            modified: modified.and_then(|at| u32::try_from(at.as_secs()).ok()),
            owner: "".into(),
            group: "".into(),
            mode: 0,
        });
    }
    Ok(entries)
}

#[cfg(windows)]
fn is_hidden(_: &str, meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    meta.file_attributes() & HIDDEN != 0
}

#[cfg(not(windows))]
fn is_hidden(name: &str, _: &std::fs::Metadata) -> bool {
    name.starts_with('.')
}

/// The top folders of this computer: drives on Windows, `/` elsewhere.
pub fn local_roots() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        let drives = unsafe { windows::Win32::Storage::FileSystem::GetLogicalDrives() };
        (0..26u8)
            .filter(|i| drives & (1 << i) != 0)
            .map(|i| format!("{}:\\", (b'A' + i) as char).into())
            .collect()
    }
    #[cfg(not(windows))]
    {
        vec!["/".into()]
    }
}
