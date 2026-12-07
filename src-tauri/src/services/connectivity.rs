use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::timeout;

const TARGET_HOST_PORT: &str = "desktop.officemeetings.net:443";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Performs a lightweight TCP reachability probe to `desktop.officemeetings.net:443`.
pub async fn is_hosted_app_reachable() -> bool {
    matches!(
        timeout(CONNECT_TIMEOUT, TcpStream::connect(TARGET_HOST_PORT)).await,
        Ok(Ok(_))
    )
}
