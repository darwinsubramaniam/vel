use std::net::SocketAddr;
use std::sync::Arc;

use mdns_sd::{ServiceDaemon, ServiceInfo};
use tokio::net::{TcpListener, UdpSocket};
use tokio_rustls::TlsAcceptor;
use vel_core::{Message, ScreenId, VelError, VelResult, framing, MDNS_SERVICE_TYPE};

use crate::tls::make_server_tls;

/// A connected client session — one per accepted TCP connection.
/// Fields are used from Step 4 onwards (input routing, topology lookup).
#[allow(dead_code)]
struct Session {
    id: ScreenId,
    name: String,
    addr: SocketAddr,
}

pub struct Server {
    listener: TcpListener,
    udp: Arc<UdpSocket>,
    acceptor: TlsAcceptor,
    _mdns: ServiceDaemon, // kept alive to maintain mDNS advertisement
    port: u16,
}

impl Server {
    /// Bind on `port` (use 0 for OS-assigned) and prepare for connections.
    pub async fn bind(port: u16) -> VelResult<Self> {
        let listener = TcpListener::bind(("0.0.0.0", port)).await?;
        let port = listener.local_addr()?.port();

        let udp = Arc::new(UdpSocket::bind(("0.0.0.0", port)).await?);

        let hostname = hostname();
        let (tls_config, _cert_der) = make_server_tls(vec![hostname.clone(), "vel.local".into()])?;
        let acceptor = TlsAcceptor::from(tls_config);

        let mdns = ServiceDaemon::new()
            .map_err(|e| VelError::Platform(format!("mDNS daemon error: {e}")))?;
        advertise_mdns(&mdns, &hostname, port)?;

        tracing::info!(port, "vel server bound");
        Ok(Self { listener, udp, acceptor, _mdns: mdns, port })
    }

    pub fn local_port(&self) -> u16 {
        self.port
    }

    /// Accept connections and handle each in a spawned task.
    pub async fn run(self) -> VelResult<()> {
        let acceptor = self.acceptor;
        loop {
            let (stream, addr) = self.listener.accept().await?;
            tracing::info!(%addr, "incoming TCP connection");

            let acceptor = acceptor.clone();
            let udp = Arc::clone(&self.udp);

            tokio::spawn(async move {
                if let Err(e) = handle_session(stream, addr, acceptor, udp).await {
                    tracing::warn!(%addr, "session error: {e}");
                }
            });
        }
    }
}

async fn handle_session(
    stream: tokio::net::TcpStream,
    addr: SocketAddr,
    acceptor: TlsAcceptor,
    _udp: Arc<UdpSocket>,
) -> VelResult<()> {
    let mut tls = acceptor.accept(stream).await
        .map_err(|e| VelError::Platform(format!("TLS handshake failed: {e}")))?;

    // Expect Hello from client
    let hello = framing::recv(&mut tls).await?;
    let (id, name) = match hello {
        Message::Hello { screen_id, name } => (screen_id, name),
        other => return Err(VelError::Platform(format!("expected Hello, got {other:?}"))),
    };

    tracing::info!(%addr, %id, %name, "client connected");

    // Respond with server's own Hello
    let server_id = vel_core::ScreenId::new_v4();
    framing::send(&mut tls, &Message::Hello {
        screen_id: server_id,
        name: hostname(),
    })
    .await?;

    let _session = Session { id, name, addr };

    // Message loop — forward events to platform layer (Step 4)
    loop {
        match framing::recv(&mut tls).await {
            Ok(Message::Heartbeat) => {
                framing::send(&mut tls, &Message::Heartbeat).await?;
            }
            Ok(Message::Disconnect) | Err(VelError::Io(_)) => {
                tracing::info!(%addr, "client disconnected");
                break;
            }
            Ok(msg) => {
                tracing::debug!(?msg, "received from client");
            }
            Err(e) => return Err(e),
        }
    }

    Ok(())
}

fn advertise_mdns(mdns: &ServiceDaemon, hostname: &str, port: u16) -> VelResult<()> {
    let service_name = format!("vel-{hostname}");
    let info = ServiceInfo::new(
        MDNS_SERVICE_TYPE,
        &service_name,
        &format!("{hostname}.local."),
        "",
        port,
        None,
    )
    .map_err(|e| VelError::Platform(format!("mDNS service info error: {e}")))?;

    mdns.register(info)
        .map_err(|e| VelError::Platform(format!("mDNS register error: {e}")))?;

    tracing::info!(service = %service_name, port, "mDNS service advertised");
    Ok(())
}

fn hostname() -> String {
    hostname::get()
        .ok()
        .and_then(|h| h.into_string().ok())
        .unwrap_or_else(|| "vel-server".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn server_binds_on_random_port() {
        let server = Server::bind(0).await.unwrap();
        assert!(server.local_port() > 0);
    }
}
