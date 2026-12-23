//! Compiled only with the `demo-server` feature: starts an in-memory server for trying the app
//! without a real one. Does not touch the disk or the password vault.

use butterfile_core::{Group, Login, Secret, Server, Store, Vault};
use butterfile_test_server::{Files, TestServer, USER};

/// If `BUTTERFILE_TEST_SERVER="address password"` is set, registers that server, so its memory is
/// not counted as the app's when measuring. Otherwise the server runs in this process.
pub async fn start(vault: &Vault) -> Result<(Store, Option<TestServer>), Box<dyn std::error::Error>> {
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
        Ok(())
    })?;
    Ok((store, server))
}
