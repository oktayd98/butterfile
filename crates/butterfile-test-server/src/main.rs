//! Runs in a separate process so that the server's memory is not counted as the app's when
//! measuring.
//! Usage: butterfile-test-server [one-way-latency-ms] [questions | code]

use std::time::Duration;

use butterfile_test_server::{Files, Login, Options, TestServer};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    let latency = std::env::args().nth(1).and_then(|ms| ms.parse().ok()).unwrap_or(0);
    let login = match std::env::args().nth(2).as_deref() {
        Some("questions") => Login::Questions,
        Some("code") => Login::QuestionsWithCode,
        _ => Login::Password,
    };
    let options = Options { login, one_way_latency: Duration::from_millis(latency), ..Default::default() };
    let server = TestServer::start_with(Files::sample(), options).await?;
    // The app takes this line in the BUTTERFILE_TEST_SERVER environment variable.
    println!("{} {} {}", server.address, server.password, server.fingerprint);
    std::future::pending().await
}
