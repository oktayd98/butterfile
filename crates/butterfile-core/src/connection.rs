use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use russh::{
    Disconnect, client,
    keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate},
};

use tokio::{net::TcpStream, sync::watch};

use crate::{Error, HostKey, HostKeyPolicy, Result, Sftp};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Text that does not appear in debug output or logs.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

#[derive(Debug, Clone)]
pub enum Auth {
    Password(Secret),
    KeyFile { path: PathBuf, passphrase: Option<Secret> },
}

#[derive(Debug, Clone)]
pub struct ConnectOptions {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub auth: Auth,
}

struct ClientHandler {
    host: String,
    port: u16,
    policy: Arc<dyn HostKeyPolicy>,
    /// Dropped when the session ends, which is how receivers learn that the connection closed.
    _alive: watch::Sender<()>,
}

impl client::Handler for ClientHandler {
    type Error = Error;

    async fn check_server_key(&mut self, presented: &PublicKeyOrCertificate) -> Result<bool> {
        let public = presented.public_key();
        let key = HostKey {
            host: self.host.clone(),
            port: self.port,
            algorithm: public.algorithm().to_string(),
            fingerprint: public.fingerprint(HashAlg::Sha256).to_string(),
        };

        match self.policy.known_fingerprint(&self.host, self.port) {
            Some(expected) if expected == key.fingerprint => Ok(true),
            Some(expected) => {
                Err(Error::HostKeyChanged { expected, presented: key.fingerprint })
            }
            None if self.policy.confirm_new(&key).await => {
                self.policy.remember(&key);
                Ok(true)
            }
            None => Err(Error::HostKeyRejected),
        }
    }
}

fn load_key(path: &Path, passphrase: Option<&Secret>) -> Result<PrivateKey> {
    use russh::keys::{Error::KeyIsEncrypted, load_secret_key};
    match (load_secret_key(path, passphrase.map(Secret::expose)), passphrase) {
        (Err(KeyIsEncrypted), None) => Err(Error::PassphraseNeeded),
        // The library reports a wrong passphrase as a damaged key.
        (Err(_), Some(_)) if matches!(load_secret_key(path, None), Err(KeyIsEncrypted)) => Err(Error::WrongPassphrase),
        (loaded, _) => Ok(loaded?),
    }
}

/// A single SSH connection. SFTP and the terminal open separate channels on it.
#[derive(Clone)]
pub struct Connection {
    handle: Arc<client::Handle<ClientHandler>>,
    alive: watch::Receiver<()>,
}

impl Connection {
    pub async fn connect(options: ConnectOptions, policy: Arc<dyn HostKeyPolicy>) -> Result<Self> {
        let mut config = client::Config::default();
        config.nodelay = true;
        // The default of 2 MB limits download speed on high-latency links.
        config.window_size = 8 * 1024 * 1024;
        config.keepalive_interval = Some(Duration::from_secs(15));
        let (sender, alive) = watch::channel(());
        let handler = ClientHandler {
            host: options.host.clone(),
            port: options.port,
            policy,
            _alive: sender,
        };
        // Only the TCP connection has a time limit: approving the host key waits for the user.
        let address = (options.host.as_str(), options.port);
        let stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(address))
            .await
            .map_err(|_| Error::Timeout(CONNECT_TIMEOUT.as_secs()))??;
        stream.set_nodelay(true)?;
        let mut handle = client::connect_stream(Arc::new(config), stream, handler).await?;

        let result = match options.auth {
            Auth::Password(password) => {
                handle.authenticate_password(options.user, password.0).await?
            }
            Auth::KeyFile { path, passphrase } => {
                let key = load_key(&path, passphrase.as_ref())?;
                let hash = handle.best_supported_rsa_hash().await?.flatten();
                let key = PrivateKeyWithHashAlg::new(Arc::new(key), hash);
                handle.authenticate_publickey(options.user, key).await?
            }
        };
        if !result.success() {
            return Err(Error::AuthRejected);
        }
        Ok(Self { handle: Arc::new(handle), alive })
    }

    /// Opens new SFTP channels on the same connection.
    pub async fn open_sftp(&self) -> Result<Sftp> {
        Sftp::open(self).await
    }

    pub(crate) async fn sftp_channel(&self) -> Result<russh::ChannelStream<client::Msg>> {
        let channel = self.handle.channel_open_session().await?;
        channel.request_subsystem(true, "sftp").await?;
        Ok(channel.into_stream())
    }

    pub(crate) async fn session_channel(&self) -> Result<russh::Channel<client::Msg>> {
        Ok(self.handle.channel_open_session().await?)
    }

    /// Returns once the connection closes, whatever the reason.
    pub async fn closed(&self) {
        let mut alive = self.alive.clone();
        while alive.changed().await.is_ok() {}
    }

    pub fn is_closed(&self) -> bool {
        self.handle.is_closed()
    }

    pub async fn disconnect(&self) -> Result<()> {
        self.handle.disconnect(Disconnect::ByApplication, "", "").await?;
        Ok(())
    }
}
