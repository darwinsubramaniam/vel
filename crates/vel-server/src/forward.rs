use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use vel_core::{Message, ScreenId, VelResult, framing};

/// UDP address + TCP write channel for one connected peer.
pub type PeerRoute = (SocketAddr, mpsc::Sender<Message>);

/// Maps ScreenId → (udp_addr, tcp_write_tx) for every connected peer.
pub type RoutingTable = Arc<Mutex<HashMap<ScreenId, PeerRoute>>>;

pub struct Forwarder {
    udp: Arc<UdpSocket>,
    routing: RoutingTable,
    active_screen: Arc<Mutex<Option<ScreenId>>>,
    forwarding_flag: Arc<AtomicBool>,
}

impl Forwarder {
    pub fn new(
        udp: Arc<UdpSocket>,
        routing: RoutingTable,
        active_screen: Arc<Mutex<Option<ScreenId>>>,
        forwarding_flag: Arc<AtomicBool>,
    ) -> Self {
        Self { udp, routing, active_screen, forwarding_flag }
    }

    pub async fn run(self, mut rx: mpsc::Receiver<Message>) -> VelResult<()> {
        while let Some(msg) = rx.recv().await {
            match msg {
                Message::FocusSwitch { to } => {
                    let route = self.routing.lock().unwrap().get(&to).cloned();
                    if let Some((_, tcp_tx)) = route {
                        *self.active_screen.lock().unwrap() = Some(to);
                        self.forwarding_flag.store(true, Ordering::Relaxed);
                        let _ = tcp_tx.send(Message::FocusSwitch { to }).await;
                        tracing::info!(%to, "focus switched to client");
                    } else {
                        tracing::warn!(%to, "FocusSwitch target not in routing table — ignored");
                    }
                }

                Message::ReleaseFocus => {
                    *self.active_screen.lock().unwrap() = None;
                    self.forwarding_flag.store(false, Ordering::Relaxed);
                    tracing::info!("focus released back to server");
                }

                ref other => {
                    let active = *self.active_screen.lock().unwrap();
                    let Some(id) = active else { continue };

                    let route = self.routing.lock().unwrap().get(&id).cloned();
                    let Some((udp_addr, tcp_tx)) = route else {
                        // Peer disconnected; release focus.
                        *self.active_screen.lock().unwrap() = None;
                        self.forwarding_flag.store(false, Ordering::Relaxed);
                        continue;
                    };

                    let is_udp = matches!(other, Message::MouseMove { .. } | Message::Scroll { .. });

                    if is_udp {
                        match framing::encode_udp(&msg) {
                            Ok(bytes) => {
                                if let Err(e) = self.udp.send_to(&bytes, udp_addr).await {
                                    tracing::warn!(%udp_addr, "UDP send failed: {e}");
                                }
                            }
                            Err(e) => tracing::warn!("encode error: {e}"),
                        }
                    } else if matches!(
                        other,
                        Message::KeyEvent { .. }
                            | Message::MouseButton { .. }
                            | Message::ClipboardSync { .. }
                    ) && tcp_tx.send(msg).await.is_err() {
                        // Channel closed — peer gone; release focus.
                        *self.active_screen.lock().unwrap() = None;
                        self.forwarding_flag.store(false, Ordering::Relaxed);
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

    fn make_routing(entries: Vec<(ScreenId, SocketAddr, mpsc::Sender<Message>)>) -> RoutingTable {
        let mut map = HashMap::new();
        for (id, addr, tx) in entries {
            map.insert(id, (addr, tx));
        }
        Arc::new(Mutex::new(map))
    }

    fn make_forwarder(
        udp: Arc<UdpSocket>,
        routing: RoutingTable,
        active: Option<ScreenId>,
        forwarding_flag: Arc<AtomicBool>,
    ) -> Forwarder {
        Forwarder::new(udp, routing, Arc::new(Mutex::new(active)), forwarding_flag)
    }

    #[tokio::test]
    async fn focus_switch_sets_active_screen_and_flag() {
        let udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let peer_id = ScreenId::new_v4();
        let (tcp_tx, mut tcp_rx) = mpsc::channel::<Message>(8);
        let dummy_addr: SocketAddr = "127.0.0.1:9999".parse().unwrap();

        let routing = make_routing(vec![(peer_id, dummy_addr, tcp_tx)]);
        let active_screen = Arc::new(Mutex::new(None));
        let flag = Arc::new(AtomicBool::new(false));

        let fwd = Forwarder::new(
            Arc::clone(&udp),
            Arc::clone(&routing),
            Arc::clone(&active_screen),
            Arc::clone(&flag),
        );
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(fwd.run(rx));

        tx.send(Message::FocusSwitch { to: peer_id }).await.unwrap();

        // TCP channel should receive FocusSwitch
        let got = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            tcp_rx.recv(),
        )
        .await
        .expect("timed out")
        .unwrap();

        assert!(matches!(got, Message::FocusSwitch { .. }));
        assert!(flag.load(Ordering::Relaxed));
        assert_eq!(*active_screen.lock().unwrap(), Some(peer_id));
    }

    #[tokio::test]
    async fn release_focus_clears_active_screen_and_flag() {
        let udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let peer_id = ScreenId::new_v4();
        let routing = make_routing(vec![]);
        let active_screen = Arc::new(Mutex::new(Some(peer_id)));
        let flag = Arc::new(AtomicBool::new(true));

        let fwd = Forwarder::new(
            Arc::clone(&udp),
            Arc::clone(&routing),
            Arc::clone(&active_screen),
            Arc::clone(&flag),
        );
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(fwd.run(rx));

        tx.send(Message::ReleaseFocus).await.unwrap();

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!flag.load(Ordering::Relaxed));
        assert_eq!(*active_screen.lock().unwrap(), None);
    }

    #[tokio::test]
    async fn mouse_move_forwarded_via_udp_when_active() {
        let server_udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let client_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let client_addr = client_udp.local_addr().unwrap();

        let peer_id = ScreenId::new_v4();
        let (tcp_tx, _tcp_rx) = mpsc::channel::<Message>(8);
        let routing = make_routing(vec![(peer_id, client_addr, tcp_tx)]);
        let flag = Arc::new(AtomicBool::new(true));
        let fwd = make_forwarder(Arc::clone(&server_udp), routing, Some(peer_id), Arc::clone(&flag));

        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(fwd.run(rx));

        let msg = Message::MouseMove { x: 0.5, y: 0.3 };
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
    async fn key_event_forwarded_via_tcp_when_active() {
        let udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let dummy_addr: SocketAddr = "127.0.0.1:9999".parse().unwrap();
        let peer_id = ScreenId::new_v4();
        let (tcp_tx, mut tcp_rx) = mpsc::channel::<Message>(8);

        let routing = make_routing(vec![(peer_id, dummy_addr, tcp_tx)]);
        let flag = Arc::new(AtomicBool::new(true));
        let fwd = make_forwarder(Arc::clone(&udp), routing, Some(peer_id), flag);

        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(fwd.run(rx));

        let msg = Message::KeyEvent {
            code: 42,
            pressed: true,
            modifiers: vel_core::Modifiers::default(),
        };
        tx.send(msg.clone()).await.unwrap();

        let got = tokio::time::timeout(
            std::time::Duration::from_millis(200),
            tcp_rx.recv(),
        )
        .await
        .expect("timed out")
        .unwrap();

        assert_eq!(got, msg);
    }

    #[tokio::test]
    async fn events_dropped_when_no_active_screen() {
        let udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let routing = make_routing(vec![]);
        let flag = Arc::new(AtomicBool::new(false));
        let fwd = make_forwarder(Arc::clone(&udp), routing, None, flag);

        let (tx, rx) = mpsc::channel(8);
        let handle = tokio::spawn(fwd.run(rx));

        tx.send(Message::MouseMove { x: 0.5, y: 0.5 }).await.unwrap();
        tx.send(Message::KeyEvent {
            code: 1,
            pressed: true,
            modifiers: vel_core::Modifiers::default(),
        })
        .await
        .unwrap();
        drop(tx);

        handle.await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn focus_switch_to_unknown_peer_is_ignored() {
        let udp = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
        let routing = make_routing(vec![]);
        let active_screen = Arc::new(Mutex::new(None));
        let flag = Arc::new(AtomicBool::new(false));

        let fwd = Forwarder::new(
            Arc::clone(&udp),
            Arc::clone(&routing),
            Arc::clone(&active_screen),
            Arc::clone(&flag),
        );
        let (tx, rx) = mpsc::channel(8);
        tokio::spawn(fwd.run(rx));

        tx.send(Message::FocusSwitch { to: ScreenId::new_v4() }).await.unwrap();

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!flag.load(Ordering::Relaxed));
        assert_eq!(*active_screen.lock().unwrap(), None);
    }
}
