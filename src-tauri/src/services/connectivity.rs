use std::time::Duration;
use tokio::net::TcpStream;
use tokio::time::timeout;
use url::Url;

use crate::security::policy::HOSTED_APP_URL;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Performs a lightweight TCP reachability probe to the hosted app.
pub async fn is_hosted_app_reachable() -> bool {
    let Ok(url) = Url::parse(HOSTED_APP_URL) else { return false };
    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
        return false;
    };
    matches!(
        timeout(CONNECT_TIMEOUT, TcpStream::connect((host, port))).await,
        Ok(Ok(_))
    )
}
