use russh_sftp::protocol::StatusCode;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Ends with the ways to log in that the server accepts.
    #[error("the server refused the login{0}")]
    AuthRejected(String),
    #[error("the login was cancelled")]
    LoginCancelled,
    #[error("the server did not wait for the answer any longer")]
    LoginTimeout,
    #[error("the server key was not approved")]
    HostKeyRejected,
    #[error("the server key has changed (expected {expected}, got {presented}); the connection was stopped")]
    HostKeyChanged { expected: String, presented: String },
    #[error("already exists: {0}")]
    AlreadyExists(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("not a regular file: {0}")]
    NotAFile(String),
    #[error("the file is larger than {0} MB")]
    TooLarge(u64),
    #[error("sent, but the server did not let it get its name: {0}")]
    Unfinished(String),
    #[error("invalid name: {0}")]
    InvalidName(String),
    #[error("no permission: {0}")]
    PermissionDenied(String),
    #[error("the private key could not be read: {}", key_text(.0))]
    Key(#[from] russh::keys::Error),
    #[error("the private key has a passphrase; enter it in the server settings")]
    PassphraseNeeded,
    #[error("the passphrase of the private key is wrong")]
    WrongPassphrase,
    #[error("SSH: {}", ssh_text(.0))]
    Ssh(russh::Error),
    #[error("SFTP: {0}")]
    Sftp(russh_sftp::client::error::Error),
    #[error("{}", io_text(.0))]
    Io(#[from] std::io::Error),
    #[error("the server did not answer within {0} seconds")]
    Timeout(u64),
    #[error("the server does not open a terminal for this account")]
    TerminalDenied,
    #[error("settings file: {0}")]
    Settings(String),
    #[error("{0}")]
    S3(String),
    #[error("the access key was refused: {0}")]
    AccessKey(&'static str),
    #[error("{0}")]
    Unsupported(&'static str),
    #[error("password vault: {0}")]
    Vault(String),
}

/// The operating system words its errors in its own language; the app is in English.
pub(crate) fn io_text(error: &std::io::Error) -> String {
    match error.raw_os_error() {
        // Windows: no such host.
        Some(11001 | 11004) => "the server address was not found".into(),
        Some(code) => format!("{} (error {code})", error.kind()),
        None => error.to_string(),
    }
}

fn key_text(error: &russh::keys::Error) -> String {
    match error {
        russh::keys::Error::IO(error) => io_text(error),
        other => other.to_string(),
    }
}

fn ssh_text(error: &russh::Error) -> String {
    match error {
        russh::Error::IO(error) => io_text(error),
        other => other.to_string(),
    }
}

impl From<russh::Error> for Error {
    fn from(error: russh::Error) -> Self {
        match error {
            russh::Error::UnknownKey => Self::HostKeyRejected,
            other => Self::Ssh(other),
        }
    }
}

impl Error {
    /// Converts an error about a path on this computer, adding the path so that it can be shown.
    pub(crate) fn local(path: &std::path::Path, error: std::io::Error) -> Self {
        let shown = path.display().to_string();
        match error.kind() {
            std::io::ErrorKind::NotFound => Self::NotFound(shown),
            std::io::ErrorKind::PermissionDenied => Self::PermissionDenied(shown),
            _ => Self::Io(error),
        }
    }

    /// Converts an SFTP error, adding the path so that it can be shown to the user.
    pub(crate) fn sftp(path: &str, error: russh_sftp::client::error::Error) -> Self {
        use russh_sftp::client::error::Error as Sftp;
        match &error {
            Sftp::Status(s) if s.status_code == StatusCode::NoSuchFile => Self::NotFound(path.into()),
            Sftp::Status(s) if s.status_code == StatusCode::PermissionDenied => {
                Self::PermissionDenied(path.into())
            }
            _ => Self::Sftp(error),
        }
    }
}
