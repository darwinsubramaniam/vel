use std::time::Duration;

use vel_client::network::Connection;
use vel_core::ScreenId;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    tracing::info!("vel client starting");

    #[cfg(target_os = "macos")]
    if !vel_platform_macos::is_trusted() {
        tracing::error!("Accessibility permission required — grant in System Settings > Privacy > Accessibility");
        std::process::exit(1);
    }

    let screen_id = ScreenId::new_v4();
    let screen_name = hostname::get()
        .ok()
        .and_then(|h| h.into_string().ok())
        .unwrap_or_else(|| "vel-client".into());

    let conn = Connection::discover(screen_id, &screen_name, Duration::from_secs(10))
        .await
        .expect("discovery failed");

    tracing::info!(server = %conn.server_name, "connected");

    #[cfg(target_os = "macos")]
    conn.run_inject_loop().await.expect("inject loop error");

    #[cfg(not(target_os = "macos"))]
    tracing::warn!("inject loop not implemented for this platform");
}
