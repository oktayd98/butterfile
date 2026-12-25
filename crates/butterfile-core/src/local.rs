use std::{
    io::Read,
    path::{Path, PathBuf},
};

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

/// The names of the private SSH keys in `dir`. Only the first line of a file is looked at, never the
/// key itself. The kind of key that is preferred today comes first.
pub fn private_keys(dir: &Path) -> Vec<String> {
    let is_key = |path: &Path| {
        let mut start = [0; 40];
        path.is_file()
            && std::fs::File::open(path).and_then(|mut file| file.read(&mut start)).is_ok()
            && start.starts_with(b"-----BEGIN ")
            && start.windows(11).any(|part| part == b"PRIVATE KEY")
    };
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<_> =
        files.filter(|f| is_key(&f.path())).filter_map(|f| f.file_name().into_string().ok()).collect();
    names.sort_by_key(|name| (!name.contains("ed25519"), name.to_lowercase()));
    names
}

#[cfg(windows)]
fn is_hidden(_: &str, meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 0x2;
    meta.file_attributes() & HIDDEN != 0
}

#[cfg(target_os = "macos")]
fn is_hidden(name: &str, meta: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    /// Set on folders such as `/usr` and `~/Library`.
    const HIDDEN: u32 = 0x8000;
    name.starts_with('.') || meta.st_flags() & HIDDEN != 0
}

#[cfg(not(any(windows, target_os = "macos")))]
fn is_hidden(name: &str, _: &std::fs::Metadata) -> bool {
    name.starts_with('.')
}

/// The top folders of this computer: drives on Windows; `/` and other mounted disks on macOS.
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
        let mut roots = vec![PathBuf::from("/")];
        // The start-up disk is here too, as a link to `/`.
        let disks = std::fs::read_dir("/Volumes").into_iter().flatten().flatten();
        roots.extend(disks.filter(|d| d.file_type().is_ok_and(|t| t.is_dir())).map(|d| d.path()).filter(|path| {
            path.file_name().is_some_and(|name| !name.to_string_lossy().starts_with('.'))
        }));
        roots
    }
}
