use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use mdns_sd::{ServiceDaemon, ServiceInfo};
use serde::{Deserialize, Serialize};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;
use vel_core::{Message, ScreenId, VelError, VelResult, framing, MDNS_SERVICE_TYPE};

use crate::forward::{Forwarder, RoutingTable};
use crate::tls::make_server_tls;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisteredPeer {
    pub id: String,
    pub name: String,
}

pub type PeerRegistry = Arc<Mutex<Vec<RegisteredPeer>>>;

pub struct Server {
    listener: TcpListener,
    udp: Arc<UdpSocket>,
    acceptor: TlsAcceptor,
    _mdns: ServiceDaemon,
    port: u16,
    event_tx: mpsc::Sender<Message>,
    event_rx: mpsc::Receiver<Message>,
    peers: PeerRegistry,
    routing: RoutingTable,
    active_screen: Arc<Mutex<Option<ScreenId>>>,
    forwarding_flag: Arc<AtomicBool>,
}

impl Server {
    pub async fn bind(port: u16) -> VelResult<Self> {
        let forwarding_flag = Arc::new(AtomicBool::new(false));
        Self::bind_with_topology(port, forwarding_flag).await
    }

    pub async fn bind_with_topology(
        port: u16,
        forwarding_flag: Arc<AtomicBool>,
    ) -> VelResult<Self> {
        let listener = TcpListener::bind(("0.0.0.0", port)).await?;
        let port = listener.local_addr()?.port();

        let udp = Arc::new(UdpSocket::bind(("0.0.0.0", port)).await?);

        let host = hostname();
        let (tls_config, _cert_der) = make_server_tls(vec![host.clone(), "vel.local".into()])?;
        let acceptor = TlsAcceptor::from(tls_config);

        let mdns = ServiceDaemon::new()
            .map_err(|e| VelError::Platform(format!("mDNS daemon error: {e}")))?;
        advertise_mdns(&mdns, &host, port)?;

        let (event_tx, event_rx) = mpsc::channel(256);
        let peers = Arc::new(Mutex::new(Vec::new()));
        let routing = Arc::new(Mutex::new(HashMap::new()));
        let active_screen = Arc::new(Mutex::new(None));

        tracing::info!(port, "vel server bound");
        Ok(Self {
            listener,
            udp,
            acceptor,
            _mdns: mdns,
            port,
            event_tx,
            event_rx,
            peers,
            routing,
            active_screen,
            forwarding_flag,
        })
    }

    pub fn local_port(&self) -> u16 {
        self.port
    }

    pub fn event_sender(&self) -> mpsc::Sender<Message> {
        self.event_tx.clone()
    }

    pub fn peer_registry(&self) -> PeerRegistry {
        Arc::clone(&self.peers)
    }

    pub fn routing_table(&self) -> RoutingTable {
        Arc::clone(&self.routing)
    }

    pub async fn run(self) -> VelResult<()> {
        let Server {
            listener,
            udp,
            acceptor,
            _mdns,
            port: _,
            event_tx: _,
            event_rx,
            peers,
            routing,
            active_screen,
            forwarding_flag,
        } = self;

        let fwd = Forwarder::new(
            Arc::clone(&udp),
            Arc::clone(&routing),
            Arc::clone(&active_screen),
            Arc::clone(&forwarding_flag),
        );
        tokio::spawn(async move {
            if let Err(e) = fwd.run(event_rx).await {
                tracing::warn!("forwarder stopped: {e}");
            }
        });

        loop {
            let (stream, addr) = listener.accept().await?;
            tracing::info!(%addr, "incoming TCP connection");

            let acceptor = acceptor.clone();
            let routing = Arc::clone(&routing);
            let active_screen = Arc::clone(&active_screen);
            let forwarding_flag = Arc::clone(&forwarding_flag);
            let peers = Arc::clone(&peers);

            tokio::spawn(async move {
                if let Err(e) =
                    handle_session(stream, addr, acceptor, routing, active_screen, forwarding_flag, peers).await
                {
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
    routing: RoutingTable,
    active_screen: Arc<Mutex<Option<ScreenId>>>,
    forwarding_flag: Arc<AtomicBool>,
    peers: PeerRegistry,
) -> VelResult<()> {
    let mut tls = acceptor
        .accept(stream)
        .await
        .map_err(|e| VelError::Platform(format!("TLS handshake failed: {e}")))?;

    let hello = framing::recv(&mut tls).await?;
    let (id, name, udp_port) = match hello {
        Message::Hello { screen_id, name, udp_port } => (screen_id, name, udp_port),
        other => return Err(VelError::Platform(format!("expected Hello, got {other:?}"))),
    };

    tracing::info!(%addr, %id, %name, "client connected");

    framing::send(&mut tls, &Message::Hello {
        screen_id: ScreenId::new_v4(),
        name: hostname(),
        udp_port: 0,
    })
    .await?;

    let (write_tx, mut write_rx) = mpsc::channel::<Message>(64);

    let udp_addr = if udp_port > 0 {
        SocketAddr::new(addr.ip(), udp_port)
    } else {
        addr
    };

    routing.lock().unwrap().insert(id, (udp_addr, write_tx.clone()));
    peers.lock().unwrap().push(RegisteredPeer { id: id.to_string(), name: name.clone() });
    tracing::info!(%id, %name, %udp_addr, "peer registered");

    let (mut rd, mut wr) = tokio::io::split(tls);

    tokio::spawn(async move {
        while let Some(msg) = write_rx.recv().await {
            if framing::send(&mut wr, &msg).await.is_err() {
                break;
            }
        }
    });

    loop {
        match framing::recv(&mut rd).await {
            Ok(Message::Heartbeat) => {
                if write_tx.send(Message::Heartbeat).await.is_err() {
                    break;
                }
            }
            Ok(msg @ Message::ClipboardSync { .. }) => {
                tracing::info!(%addr, "received clipboard from client");
                if let Err(e) = crate::clipboard::write_from_message(&msg) {
                    tracing::warn!("clipboard write failed: {e}");
                }
            }
            Ok(Message::Disconnect) | Err(VelError::Io(_)) => {
                tracing::info!(%addr, "client disconnected");
                break;
            }
            Ok(msg) => tracing::debug!(?msg, "received from client"),
            Err(e) => return Err(e),
        }
    }

    routing.lock().unwrap().remove(&id);
    peers.lock().unwrap().retain(|p| p.id != id.to_string());

    // If this was the active screen, release focus.
    let mut active = active_screen.lock().unwrap();
    if *active == Some(id) {
        *active = None;
        forwarding_flag.store(false, Ordering::Relaxed);
        tracing::info!(%id, "active peer disconnected — releasing focus");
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

    #[tokio::test]
    async fn event_sender_is_clonable() {
        let server = Server::bind(0).await.unwrap();
        let tx1 = server.event_sender();
        let tx2 = server.event_sender();
        assert!(!tx1.is_closed());
        assert!(!tx2.is_closed());
    }

    #[tokio::test]
    async fn peer_registry_starts_empty() {
        let server = Server::bind(0).await.unwrap();
        assert!(server.peer_registry().lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn routing_table_starts_empty() {
        let server = Server::bind(0).await.unwrap();
        assert!(server.routing_table().lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn bind_with_topology_uses_forwarding_flag() {
        let flag = Arc::new(AtomicBool::new(false));
        let server = Server::bind_with_topology(0, Arc::clone(&flag)).await.unwrap();
        assert!(server.local_port() > 0);
        assert!(server.routing_table().lock().unwrap().is_empty());
    }
}
