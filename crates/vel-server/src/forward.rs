use std::net::SocketAddr;
use std::sync::{Arc, Mutex};

use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use vel_core::{Message, VelResult, framing};

pub struct Forwarder {
    udp: Arc<UdpSocket>,
    active_udp: Arc<Mutex<Option<SocketAddr>>>,
    active_tcp: Arc<Mutex<Option<mpsc::Sender<Message>>>>,
}

impl Forwarder {
    pub fn new(
        udp: Arc<UdpSocket>,
        active_udp: Arc<Mutex<Option<SocketAddr>>>,
        active_tcp: Arc<Mutex<Option<mpsc::Sender<Message>>>>,
    ) -> Self {
        Self { udp, active_udp, active_tcp }
    }

    pub async fn run(self, mut rx: mpsc::Receiver<Message>) -> VelResult<()> {
        while let Some(msg) = rx.recv().await {
            let is_udp = matches!(msg, Message::MouseMove { .. } | Message::Scroll { .. });
            let is_tcp = matches!(
                msg,
                Message::KeyEvent { .. } | Message::MouseButton { .. } | Message::ClipboardSync { .. }
            );

            if is_udp {
                let peer = *self.active_udp.lock().unwrap();
                if let Some(addr) = peer {
                    match framing::encode_udp(&msg) {
                        Ok(bytes) => {
                            if let Err(e) = self.udp.send_to(&bytes, addr).await {
                                tracing::warn!(%addr, "UDP send failed: {e}");
                            }
                        }
                        Err(e) => tracing::warn!("encode error: {e}"),
                    }
                }
            } else if is_tcp {
                let tx_opt = self.active_tcp.lock().unwrap().clone();
                if let Some(tx) = tx_opt {
                    if tx.send(msg).await.is_err() {
                        *self.active_tcp.lock().unwrap() = None;
                    }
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

    fn make_forwarder(
        server_udp: Arc<UdpSocket>,
        udp_peer: Option<SocketAddr>,
        tcp_tx: Option<mpsc::Sender<Message>>,
    ) -> Forwarder {
        Forwarder::new(
            server_udp,
            Arc::new(Mutex::new(udp_peer)),
            Arc::new(Mutex::new(tcp_tx)),
        )
    }

    #[tokio::test]
    async fn forwards_mouse_move_to_active_udp_peer() {
        let server_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let client_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client_addr = client_udp.local_addr().unwrap();

        let fwd = make_forwarder(Arc::clone(&server_udp), Some(client_addr), None);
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

        assert_eq!(framing::decode_udp(&buf[..n]).unwrap(), msg);
    }

    #[tokio::test]
    async fn forwards_key_event_to_active_tcp_channel() {
        let server_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let (tcp_tx, mut tcp_rx) = mpsc::channel::<Message>(8);

        let fwd = make_forwarder(Arc::clone(&server_udp), None, Some(tcp_tx));
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(fwd.run(rx));

        let msg = Message::KeyEvent {
            code: 42,
            pressed: true,
            modifiers: vel_core::Modifiers::default(),
        };
        tx.send(msg.clone()).await.unwrap();

        let received = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            tcp_rx.recv(),
        )
        .await
        .expect("timed out")
        .unwrap();

        assert_eq!(received, msg);
    }

    #[tokio::test]
    async fn forwards_mouse_button_to_tcp() {
        let server_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let (tcp_tx, mut tcp_rx) = mpsc::channel::<Message>(8);

        let fwd = make_forwarder(Arc::clone(&server_udp), None, Some(tcp_tx));
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(fwd.run(rx));

        let msg = Message::MouseButton {
            button: vel_core::MouseButton::Left,
            pressed: true,
        };
        tx.send(msg.clone()).await.unwrap();

        let received = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            tcp_rx.recv(),
        )
        .await
        .expect("timed out")
        .unwrap();

        assert_eq!(received, msg);
    }

    #[tokio::test]
    async fn skips_non_forwarded_messages() {
        let server_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let (tcp_tx, mut tcp_rx) = mpsc::channel::<Message>(8);

        let fwd = make_forwarder(Arc::clone(&server_udp), None, Some(tcp_tx));
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(fwd.run(rx));

        // Heartbeat must not be forwarded
        tx.send(Message::Heartbeat).await.unwrap();
        // A KeyEvent after it should still arrive
        tx.send(Message::KeyEvent { code: 1, pressed: false, modifiers: vel_core::Modifiers::default() })
            .await.unwrap();

        let received = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            tcp_rx.recv(),
        )
        .await
        .expect("timed out")
        .unwrap();

        assert!(matches!(received, Message::KeyEvent { .. }));
    }

    #[tokio::test]
    async fn drops_messages_when_no_active_peers() {
        let server_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let fwd = make_forwarder(Arc::clone(&server_udp), None, None);

        let (tx, rx) = mpsc::channel(8);
        let handle = tokio::spawn(fwd.run(rx));

        tx.send(Message::MouseMove { x: 0.5, y: 0.5 }).await.unwrap();
        tx.send(Message::KeyEvent { code: 1, pressed: true, modifiers: vel_core::Modifiers::default() })
            .await.unwrap();
        drop(tx);

        handle.await.unwrap().unwrap();
    }
}
