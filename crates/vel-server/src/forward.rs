use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use vel_core::{Message, VelResult, framing};

pub struct Forwarder {
    udp: Arc<UdpSocket>,
    active_peer: Arc<Mutex<Option<SocketAddr>>>,
}

impl Forwarder {
    pub fn new(udp: Arc<UdpSocket>, active_peer: Arc<Mutex<Option<SocketAddr>>>) -> Self {
        Self { udp, active_peer }
    }

    pub async fn run(self, mut rx: mpsc::Receiver<Message>) -> VelResult<()> {
        while let Some(msg) = rx.recv().await {
            let peer = *self.active_peer.lock().unwrap();
            let Some(addr) = peer else { continue };
            if matches!(msg, Message::MouseMove { .. } | Message::Scroll { .. }) {
                match framing::encode_udp(&msg) {
                    Ok(bytes) => {
                        if let Err(e) = self.udp.send_to(&bytes, addr).await {
                            tracing::warn!(%addr, "UDP send failed: {e}");
                        }
                    }
                    Err(e) => tracing::warn!("encode error: {e}"),
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::UdpSocket;

    #[tokio::test]
    async fn forwards_mouse_move_to_active_peer() {
        let server_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let client_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client_addr: SocketAddr = client_udp.local_addr().unwrap();

        let active_peer = Arc::new(Mutex::new(Some(client_addr)));
        let fwd = Forwarder::new(Arc::clone(&server_udp), Arc::clone(&active_peer));

        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(fwd.run(rx));

        let msg = Message::MouseMove { x: 0.1, y: 0.2 };
        tx.send(msg.clone()).await.unwrap();

        let mut buf = vec![0u8; 256];
        let n = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            client_udp.recv(&mut buf),
        )
        .await
        .expect("timed out")
        .unwrap();

        let decoded = framing::decode_udp(&buf[..n]).unwrap();
        assert_eq!(decoded, msg);
    }

    #[tokio::test]
    async fn skips_non_mouse_messages() {
        let server_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let client_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client_addr: SocketAddr = client_udp.local_addr().unwrap();

        let active_peer = Arc::new(Mutex::new(Some(client_addr)));
        let fwd = Forwarder::new(Arc::clone(&server_udp), Arc::clone(&active_peer));

        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(fwd.run(rx));

        // Heartbeat should NOT be forwarded via UDP
        tx.send(Message::Heartbeat).await.unwrap();
        // Send a real mouse event after to confirm the channel is being processed
        tx.send(Message::MouseMove { x: 1.0, y: 2.0 }).await.unwrap();

        let mut buf = vec![0u8; 256];
        let n = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            client_udp.recv(&mut buf),
        )
        .await
        .expect("timed out")
        .unwrap();

        let decoded = framing::decode_udp(&buf[..n]).unwrap();
        // Only the MouseMove arrives, not the Heartbeat
        assert!(matches!(decoded, Message::MouseMove { .. }));
    }

    #[tokio::test]
    async fn drops_messages_when_no_active_peer() {
        let server_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let active_peer = Arc::new(Mutex::new(None::<SocketAddr>));
        let fwd = Forwarder::new(Arc::clone(&server_udp), Arc::clone(&active_peer));

        let (tx, rx) = mpsc::channel(8);
        let handle = tokio::spawn(fwd.run(rx));

        tx.send(Message::MouseMove { x: 0.5, y: 0.5 }).await.unwrap();
        drop(tx);
        // Should complete without error
        handle.await.unwrap().unwrap();
    }
}
