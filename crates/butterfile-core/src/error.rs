use russh_sftp::protocol::StatusCode;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("kimlik doğrulama reddedildi")]
    AuthRejected,
    #[error("sunucu anahtarı onaylanmadı")]
    HostKeyRejected,
    #[error("sunucu anahtarı değişmiş (beklenen {expected}, gelen {presented}); bağlantı durduruldu")]
    HostKeyChanged { expected: String, presented: String },
    #[error("hedefte aynı adlı dosya var: {0}")]
    AlreadyExists(String),
    #[error("bulunamadı: {0}")]
    NotFound(String),
    #[error("normal bir dosya değil: {0}")]
    NotAFile(String),
    #[error("geçersiz ad: {0}")]
    InvalidName(String),
    #[error("izin yok: {0}")]
    PermissionDenied(String),
    #[error("özel anahtar okunamadı: {0}")]
    Key(#[from] russh::keys::Error),
    #[error("SSH: {0}")]
    Ssh(russh::Error),
    #[error("SFTP: {0}")]
    Sftp(russh_sftp::client::error::Error),
    #[error("dosya: {0}")]
    Io(#[from] std::io::Error),
    #[error("sunucu {0} saniye içinde yanıt vermedi")]
    Timeout(u64),
    #[error("sunucu bu hesaba terminal açmıyor")]
    TerminalDenied,
    #[error("ayar dosyası: {0}")]
    Settings(String),
    #[error("parola kasası: {0}")]
    Vault(String),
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
