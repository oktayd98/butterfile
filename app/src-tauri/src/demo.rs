//! Compiled only with the `demo-server` feature: starts an in-memory server for trying the app
//! without a real one. Does not touch the disk or the password vault.

use butterfile_core::{Group, Login, Secret, Server, Store, Vault};
use butterfile_test_server::{BUCKET, Files, S3Server, TestServer, USER};

/// If `BUTTERFILE_TEST_SERVER="address password"` is set, registers that server, so its memory is
/// not counted as the app's when measuring. Otherwise the server runs in this process.
pub async fn start(vault: &Vault) -> Result<(Store, (Option<TestServer>, S3Server)), Box<dyn std::error::Error>> {
    let (port, password, server) = match std::env::var("BUTTERFILE_TEST_SERVER") {
        Ok(value) => {
            let mut parts = value.split_whitespace();
            let address: std::net::SocketAddr = parts.next().unwrap_or_default().parse()?;
            (address.port(), parts.next().unwrap_or_default().to_owned(), None)
        }
        Err(_) => {
            let server = TestServer::start(Files::sample()).await?;
            (server.address.port(), server.password.clone(), Some(server))
        }
    };
    let store = Store::memory();
    let entry = |id: &str, name: &str, port: u16| Server {
        id: id.into(),
        name: name.into(),
        host: "127.0.0.1".into(),
        port,
        user: USER.into(),
        login: Login::Password,
    };
    vault.set("demo-1", Secret::new(password.clone()))?;
    vault.set("demo-2", Secret::new(password.clone()))?;
    vault.set("demo-3", Secret::new(password))?;
    let s3 = S3Server::start(0).await?;
    for (key, content) in [
        ("index.html", "<h1>Hello from S3</h1>\n"),
        ("images/logo.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"64\" height=\"64\"><circle cx=\"32\" cy=\"32\" r=\"30\"/></svg>\n"),
        ("logs/2026/january.log", "started\n"),
        ("notes.txt", "First line\n"),
    ] {
        s3.put(key, content);
    }
    s3.state.lock().unwrap().no_bucket_list = true;
    vault.set("demo-s3", Secret::new(s3.secret.clone()))?;
    let files = Server {
        id: "demo-s3".into(),
        name: "files".into(),
        host: format!("http://{}", s3.address),
        port: 443,
        user: s3.key_id.clone(),
        login: Login::S3 { region: String::new(), bucket: BUCKET.into() },
    };
    let group = |id: &str, name: &str, color: &str, servers| Group {
        id: id.into(),
        name: name.into(),
        color: color.into(),
        open: true,
        servers,
    };
    store.update(|s| {
        s.groups = vec![
            group("g1", "Production", "red", vec![entry("demo-1", "web-01", port)]),
            group("g2", "Test", "blue", vec![entry("demo-2", "staging", port)]),
            group("g3", "Personal", "green", vec![]),
        ];
        s.servers = vec![entry("demo-3", "backup", port)];
        // The other window tests count the servers.
        if std::env::var_os("BUTTERFILE_DEMO_S3").is_some() {
            s.servers.push(files);
        }
        Ok(())
    })?;
    Ok((store, (server, s3)))
}
