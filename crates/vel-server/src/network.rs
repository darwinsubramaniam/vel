use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use mdns_sd::{ServiceDaemon, ServiceInfo};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::mpsc;
use tokio_rustls::TlsAcceptor;
use vel_core::{Message, ScreenId, VelError, VelResult, framing, MDNS_SERVICE_TYPE};

use crate::forward::Forwarder;
use crate::tls::make_server_tls;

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
    _mdns: ServiceDaemon,
    port: u16,
    event_tx: mpsc::Sender<Message>,
    event_rx: mpsc::Receiver<Message>,
}

impl Server {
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

        let (event_tx, event_rx) = mpsc::channel(256);

        tracing::info!(port, "vel server bound");
        Ok(Self { listener, udp, acceptor, _mdns: mdns, port, event_tx, event_rx })
    }

    pub fn local_port(&self) -> u16 {
        self.port
    }

    pub fn event_sender(&self) -> mpsc::Sender<Message> {
        self.event_tx.clone()
    }

    pub async fn run(self) -> VelResult<()> {
        let Server { listener, udp, acceptor, _mdns, port: _, event_tx: _, event_rx, .. } = self;

        let active_udp: Arc<Mutex<Option<SocketAddr>>> = Arc::new(Mutex::new(None));
        let active_tcp: Arc<Mutex<Option<mpsc::Sender<Message>>>> = Arc::new(Mutex::new(None));

        let fwd = Forwarder::new(Arc::clone(&udp), Arc::clone(&active_udp), Arc::clone(&active_tcp));
        tokio::spawn(async move {
            if let Err(e) = fwd.run(event_rx).await {
                tracing::warn!("forwarder stopped: {e}");
            }
        });

        loop {
            let (stream, addr) = listener.accept().await?;
            tracing::info!(%addr, "incoming TCP connection");

            let acceptor = acceptor.clone();
            let a_udp = Arc::clone(&active_udp);
            let a_tcp = Arc::clone(&active_tcp);

            tokio::spawn(async move {
                if let Err(e) = handle_session(stream, addr, acceptor, a_udp, a_tcp).await {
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
    active_udp: Arc<Mutex<Option<SocketAddr>>>,
    active_tcp: Arc<Mutex<Option<mpsc::Sender<Message>>>>,
) -> VelResult<()> {
    let mut tls = acceptor.accept(stream).await
        .map_err(|e| VelError::Platform(format!("TLS handshake failed: {e}")))?;

    let hello = framing::recv(&mut tls).await?;
    let (id, name, udp_port) = match hello {
        Message::Hello { screen_id, name, udp_port } => (screen_id, name, udp_port),
        other => return Err(VelError::Platform(format!("expected Hello, got {other:?}"))),
    };

    tracing::info!(%addr, %id, %name, "client connected");

    framing::send(&mut tls, &Message::Hello {
        screen_id: vel_core::ScreenId::new_v4(),
        name: hostname(),
        udp_port: 0,
    })
    .await?;

    // Per-session write channel — keyboard/button events arrive here from the forwarder
    let (write_tx, mut write_rx) = mpsc::channel::<Message>(64);

    if udp_port > 0 {
        let mut peer = active_udp.lock().unwrap();
        if peer.is_none() {
            *peer = Some(SocketAddr::new(addr.ip(), udp_port));
            tracing::info!("registered UDP peer: {}:{}", addr.ip(), udp_port);
        }
    }
    {
        let mut tcp = active_tcp.lock().unwrap();
        if tcp.is_none() {
            *tcp = Some(write_tx.clone());
            tracing::info!(%addr, "registered TCP active session");
        }
    }

    let _session = Session { id, name, addr };

    // Split TLS so reader and writer operate independently
    let (mut rd, mut wr) = tokio::io::split(tls);

    // Writer task: drains the write channel and sends to client
    tokio::spawn(async move {
        while let Some(msg) = write_rx.recv().await {
            if framing::send(&mut wr, &msg).await.is_err() {
                break;
            }
        }
    });

    // Reader loop: heartbeat replies are queued through write_tx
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

    // Clear routing state so forwarder stops trying to reach this session
    *active_tcp.lock().unwrap() = None;
    if active_udp.lock().unwrap().map(|a| a.ip()) == Some(addr.ip()) {
        *active_udp.lock().unwrap() = None;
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
}
