use vel_server::network::Server;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    tracing::info!("vel server starting");

    let server = Server::bind(0).await.expect("server bind");
    tracing::info!(port = server.local_port(), "listening");

    #[cfg(target_os = "macos")]
    {
        if !vel_platform_macos::is_trusted() {
            tracing::error!("Accessibility permission required — grant in System Settings > Privacy > Accessibility");
            std::process::exit(1);
        }
        let tx = server.event_sender();
        let capture = vel_platform_macos::EventCapture::start()
            .expect("event capture");
        tokio::task::spawn_blocking(move || {
            while let Some(msg) = capture.recv() {
                if tx.blocking_send(msg).is_err() {
                    break;
                }
            }
        });
    }

    server.run().await.expect("server error");
}
