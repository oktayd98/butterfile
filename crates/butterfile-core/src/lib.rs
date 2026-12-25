//! The Butterfile core. This library depends on no UI library; it must keep working unchanged if
//! another UI replaces Tauri.

mod connection;
mod error;
mod host_key;
mod local;
mod login;
mod names;
mod s3;
mod sftp;
mod storage;
mod store;
mod terminal;
mod transfer;
mod vault;

pub use connection::{Auth, ConnectOptions, Connection, Secret};
pub use error::{Error, Result};
pub use host_key::{HostKey, HostKeyPolicy, MemoryHostKeys};
pub use local::{list_local, local_roots, private_keys};
pub use login::{LoginPrompt, LoginPrompts, LoginQuestion, NoPrompts};
pub use names::{sort_key, windows_safe_name};
pub use s3::{S3, S3Options};
pub use sftp::{Entry, EntryKind, Sftp, SftpFile, WalkItem, child_path, join_remote, typed_path};
pub use storage::{RemoteFile, Storage};
pub use store::{Group, KnownHost, Login, Server, Settings, Store, StoredHostKeys, Theme, new_id};
pub use terminal::{Terminal, TerminalOutput};
pub use transfer::{Conflict, Direction, OnConflict, Transfer, TransferState, Transfers, place};
pub use vault::Vault;
