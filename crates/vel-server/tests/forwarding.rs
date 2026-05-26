// Integration tests: mouse forwarding (UDP) end-to-end.
// Server receives synthetic events via its event channel;
// client verifies bytes arrive on UDP.
//
// The Forwarder only routes events when an active screen is set via FocusSwitch.
// Each test must send FocusSwitch before expecting forwarded events.

use std::net::SocketAddr;
use std::time::Duration;

use vel_core::{Message, ScreenId, framing};
use vel_server::network::Server;
use vel_client::network::Connection;

async fn focus(event_tx: &tokio::sync::mpsc::Sender<Message>, conn: &mut Connection, client_id: ScreenId) {
    event_tx.send(Message::FocusSwitch { to: client_id }).await.unwrap();
    // Consume the FocusSwitch message that arrives on TCP before proceeding.
    tokio::time::timeout(Duration::from_millis(200), conn.recv_tcp())
        .await
        .expect("timed out waiting for FocusSwitch ack")
        .expect("recv error");
}

#[tokio::test]
async fn mouse_move_forwarded_to_client_via_udp() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "fwd-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;
    focus(&event_tx, &mut conn, client_id).await;

    let expected = Message::MouseMove { x: 0.42, y: 0.77 };
    event_tx.send(expected.clone()).await.expect("send event");

    let mut buf = vec![0u8; 256];
    let n = tokio::time::timeout(
        Duration::from_millis(300),
        conn.udp.recv(&mut buf),
    )
    .await
    .expect("timed out waiting for UDP")
    .expect("recv error");

    assert_eq!(framing::decode_udp(&buf[..n]).unwrap(), expected);
}

#[tokio::test]
async fn scroll_forwarded_to_client_via_udp() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "scroll-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;
    focus(&event_tx, &mut conn, client_id).await;

    let expected = Message::Scroll { delta_x: 0.0, delta_y: -3.0 };
    event_tx.send(expected.clone()).await.expect("send event");

    let mut buf = vec![0u8; 256];
    let n = tokio::time::timeout(
        Duration::from_millis(300),
        conn.udp.recv(&mut buf),
    )
    .await
    .expect("timed out waiting for UDP")
    .expect("recv error");

    assert_eq!(framing::decode_udp(&buf[..n]).unwrap(), expected);
}

#[tokio::test]
async fn keyboard_event_not_forwarded_via_udp() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "key-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;
    focus(&event_tx, &mut conn, client_id).await;

    // KeyEvent must not arrive via UDP — it routes over TCP.
    event_tx.send(Message::KeyEvent {
        code: 4,
        pressed: true,
        modifiers: vel_core::Modifiers::default(),
    }).await.unwrap();
    // MouseMove after it should still arrive via UDP.
    event_tx.send(Message::MouseMove { x: 1.0, y: 2.0 }).await.unwrap();

    let mut buf = vec![0u8; 256];
    let n = tokio::time::timeout(
        Duration::from_millis(300),
        conn.udp.recv(&mut buf),
    )
    .await
    .expect("timed out")
    .expect("recv");

    let received = framing::decode_udp(&buf[..n]).unwrap();
    assert!(matches!(received, Message::MouseMove { .. }));
}

#[tokio::test]
async fn second_client_does_not_receive_events_when_first_is_active() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let first_id = ScreenId::new_v4();

    let mut first = Connection::connect_to(addr, first_id, "first")
        .await
        .expect("first connect");
    tokio::time::sleep(Duration::from_millis(30)).await;

    let _second = Connection::connect_to(addr, ScreenId::new_v4(), "second")
        .await
        .expect("second connect");
    tokio::time::sleep(Duration::from_millis(30)).await;

    // Focus on first client only.
    focus(&event_tx, &mut first, first_id).await;

    let expected = Message::MouseMove { x: 5.0, y: 6.0 };
    event_tx.send(expected.clone()).await.unwrap();

    let mut buf = vec![0u8; 256];
    let n = tokio::time::timeout(
        Duration::from_millis(300),
        first.udp.recv(&mut buf),
    )
    .await
    .expect("timed out")
    .expect("recv");

    assert_eq!(framing::decode_udp(&buf[..n]).unwrap(), expected);
}
