//! SFTP server (and a small S3 service) that listens only on 127.0.0.1 and keeps its files in memory. The password is
//! generated at random on every run; nothing is written to disk.

mod files;
mod latency;
mod s3;
mod session;

use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use rand::RngExt;
use russh::{
    MethodKind, MethodSet,
    keys::{Algorithm, HashAlg, PrivateKey},
    server::Server as _,
};
use tokio::{net::TcpListener, task::JoinHandle};

pub use files::{Files, generated};
pub use s3::{BUCKET, S3Server, State as S3State};

pub const USER: &str = "demo";

/// The one-time code of the servers that ask for one.
pub const CODE: &str = "123456";

/// How the server lets people in.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum Login {
    #[default]
    Password,
    /// Asks for the password as a question ("keyboard-interactive") and does not take it directly.
    Questions,
    /// Asks for the password, then for a code.
    QuestionsWithCode,
    /// Takes the password directly, then asks for a code.
    PasswordThenCode,
}

impl Login {
    fn methods(self) -> MethodSet {
        MethodSet::from(match self {
            Self::Password | Self::PasswordThenCode => &[MethodKind::Password][..],
            Self::Questions | Self::QuestionsWithCode => &[MethodKind::KeyboardInteractive][..],
        })
    }
}

pub struct TestServer {
    pub address: SocketAddr,
    pub password: String,
    pub fingerprint: String,
    pub files: Files,
    tasks: Vec<JoinHandle<()>>,
}

#[derive(Default)]
pub struct Options {
    /// Picks a random port when empty.
    pub port: u16,
    /// Delay added in each direction; the round trip takes twice as long.
    pub one_way_latency: Duration,
    pub host_key: Option<PrivateKey>,
    /// Acts like a server without OpenSSH's `posix-rename` extension.
    pub no_posix_rename: bool,
    pub login: Login,
}

pub fn random_host_key() -> PrivateKey {
    PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).expect("could not generate an ed25519 key")
}

impl TestServer {
    pub async fn start(files: Files) -> io::Result<Self> {
        Self::start_with(files, Options::default()).await
    }

    pub async fn start_with(files: Files, options: Options) -> io::Result<Self> {
        let key = options.host_key.unwrap_or_else(random_host_key);
        let fingerprint = key.public_key().fingerprint(HashAlg::Sha256).to_string();
        let password: String =
            rand::rng().sample_iter(rand::distr::Alphanumeric).take(24).map(char::from).collect();

        let mut config = russh::server::Config::default();
        config.keys = vec![key];
        config.auth_rejection_time = Duration::from_millis(50);
        config.auth_rejection_time_initial = Some(Duration::ZERO);
        config.window_size = 8 * 1024 * 1024;
        config.nodelay = true;
        config.methods = options.login.methods();
        let config = Arc::new(config);

        let mut tasks = Vec::new();
        let delayed = !options.one_way_latency.is_zero();
        let port = if delayed { 0 } else { options.port };
        let listener = TcpListener::bind(("127.0.0.1", port)).await?;
        let mut address = listener.local_addr()?;
        let mut server = session::Server {
            files: files.clone(),
            password: password.clone().into(),
            posix_rename: !options.no_posix_rename,
            login: options.login,
        };
        tasks.push(tokio::spawn(async move {
            let _ = server.run_on_socket(config, &listener).await;
        }));

        if delayed {
            let front = TcpListener::bind(("127.0.0.1", options.port)).await?;
            let target = std::mem::replace(&mut address, front.local_addr()?);
            tasks.push(tokio::spawn(latency::proxy(front, target, options.one_way_latency)));
        }
        Ok(Self { address, password, fingerprint, files, tasks })
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.tasks.iter().for_each(JoinHandle::abort);
    }
}
