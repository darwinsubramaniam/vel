use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use mdns_sd::{ServiceDaemon, ServiceEvent};
use tokio::net::{TcpStream, UdpSocket};
use tokio_rustls::TlsConnector;
use rustls::pki_types::ServerName;
use vel_core::{Message, ScreenId, VelError, VelResult, framing, MDNS_SERVICE_TYPE};

use crate::tls::make_client_tls;

pub struct Connection {
    tls: tokio_rustls::client::TlsStream<TcpStream>,
    pub udp: UdpSocket,
    pub server_id: ScreenId,
    pub server_name: String,
}

impl Connection {
    pub async fn discover(
        screen_id: ScreenId,
        screen_name: &str,
        timeout: Duration,
    ) -> VelResult<Self> {
        let addr = discover_mdns(timeout).await?;
        Self::connect_to(addr, screen_id, screen_name).await
    }

    pub async fn connect_to(
        addr: SocketAddr,
        screen_id: ScreenId,
        screen_name: &str,
    ) -> VelResult<Self> {
        let tcp = TcpStream::connect(addr).await?;
        let connector = TlsConnector::from(make_client_tls());
        let server_name = ServerName::try_from("vel.local")
            .map_err(|e| VelError::Platform(format!("invalid server name: {e}")))?;

        let mut tls = connector
            .connect(server_name, tcp)
            .await
            .map_err(|e| VelError::Platform(format!("TLS connect failed: {e}")))?;

        let udp = UdpSocket::bind("0.0.0.0:0").await?;
        let udp_port = udp.local_addr()?.port();

        framing::send(&mut tls, &Message::Hello {
            screen_id,
            name: screen_name.to_string(),
            udp_port,
        })
        .await?;

        let (server_id, server_name) = match framing::recv(&mut tls).await? {
            Message::Hello { screen_id, name, .. } => (screen_id, name),
            other => {
                return Err(VelError::Platform(format!("expected Hello, got {other:?}")));
            }
        };

        tracing::info!(%addr, %server_id, %server_name, "connected to vel server");

        udp.connect(SocketAddr::new(addr.ip(), addr.port())).await?;

        Ok(Self { tls, udp, server_id, server_name })
    }

    pub async fn send_tcp(&mut self, msg: &Message) -> VelResult<()> {
        framing::send(&mut self.tls, msg).await
    }

    pub async fn recv_tcp(&mut self) -> VelResult<Message> {
        framing::recv(&mut self.tls).await
    }

    pub async fn send_udp(&self, msg: &Message) -> VelResult<()> {
        let bytes = framing::encode_udp(msg)?;
        self.udp.send(&bytes).await?;
        Ok(())
    }

    pub async fn recv_udp(&self) -> VelResult<Message> {
        let mut buf = vec![0u8; 1500];
        let n = self.udp.recv(&mut buf).await?;
        framing::decode_udp(&buf[..n])
    }

    /// Receive keyboard and mouse events and inject them locally.
    /// Handles TCP (keyboard, mouse buttons) and UDP (mouse move, scroll) concurrently.
    /// Exits when the TCP connection closes.
    pub async fn run(&mut self) -> VelResult<()> {
        let mut udp_buf = vec![0u8; 1500];
        loop {
            tokio::select! {
                result = framing::recv(&mut self.tls) => {
                    match result {
                        Ok(Message::Heartbeat) => {
                            framing::send(&mut self.tls, &Message::Heartbeat).await?;
                        }
                        Ok(Message::Disconnect) | Err(VelError::Io(_)) => break,
                        Ok(msg @ Message::ClipboardSync { .. }) => {
                            if let Err(e) = crate::clipboard::write_from_message(&msg) {
                                tracing::warn!("clipboard write failed: {e}");
                            }
                        }
                        Ok(Message::FocusSwitch { .. }) => {
                            // Server is switching focus back to us — send our clipboard
                            match crate::clipboard::read_as_message() {
                                Ok(Some(sync)) => {
                                    if let Err(e) = framing::send(&mut self.tls, &sync).await {
                                        tracing::warn!("clipboard send failed: {e}");
                                    }
                                }
                                Ok(None) => {}
                                Err(e) => tracing::warn!("clipboard read failed: {e}"),
                            }
                        }
                        Ok(msg) => self.inject_local(&msg),
                        Err(e) => return Err(e),
                    }
                }
                result = self.udp.recv(&mut udp_buf) => {
                    match result {
                        Ok(n) => {
                            match framing::decode_udp(&udp_buf[..n]) {
                                Ok(msg) => self.inject_local(&msg),
                                Err(e) => tracing::warn!("UDP decode: {e}"),
                            }
                        }
                        Err(e) => tracing::warn!("UDP recv: {e}"),
                    }
                }
            }
        }
        Ok(())
    }

    fn inject_local(&self, msg: &Message) {
        // CGEvent APIs require a running macOS app context — skip in tests to avoid SIGSEGV.
        #[cfg(all(target_os = "macos", not(test)))]
        if let Err(e) = vel_platform_macos::inject(msg) {
            tracing::warn!("inject error: {e}");
        }
        #[cfg(any(not(target_os = "macos"), test))]
        let _ = msg;
    }
}

async fn discover_mdns(timeout: Duration) -> VelResult<SocketAddr> {
    let mdns = ServiceDaemon::new()
        .map_err(|e| VelError::Platform(format!("mDNS daemon error: {e}")))?;
    let receiver = mdns
        .browse(MDNS_SERVICE_TYPE)
        .map_err(|e| VelError::Platform(format!("mDNS browse error: {e}")))?;

    let deadline = tokio::time::Instant::now() + timeout;

    loop {
        if tokio::time::Instant::now() >= deadline {
            return Err(VelError::Platform(
                "mDNS discovery timed out — no vel server found on LAN".into(),
            ));
        }

        if let Ok(ServiceEvent::ServiceResolved(info)) = receiver.try_recv() {
            let ip: IpAddr = info
                .get_addresses_v4()
                .iter()
                .next()
                .copied()
                .map(IpAddr::V4)
                .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));

            let addr = SocketAddr::new(ip, info.get_port());
            tracing::info!(%addr, "discovered vel server via mDNS");
            return Ok(addr);
        }

        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_type_exists() {
        fn _assert_fields(c: Connection) {
            let _: ScreenId = c.server_id;
            let _: String = c.server_name;
        }
    }
}
