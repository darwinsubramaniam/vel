// Integration test: mouse forwarding end-to-end.
// Server receives a synthetic MouseMove via its event channel,
// client verifies the exact bytes arrive via UDP.

use std::net::SocketAddr;
use std::time::Duration;

use vel_core::{Message, ScreenId, framing};
use vel_server::network::Server;
use vel_client::network::Connection;

#[tokio::test]
async fn mouse_move_forwarded_to_client_via_udp() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let conn = Connection::connect_to(addr, ScreenId::new_v4(), "fwd-test")
        .await
        .expect("client connect");

    // Give the session handler time to register the active peer
    tokio::time::sleep(Duration::from_millis(30)).await;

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

    let received = framing::decode_udp(&buf[..n]).expect("decode");
    assert_eq!(received, expected);
}

#[tokio::test]
async fn scroll_forwarded_to_client_via_udp() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let conn = Connection::connect_to(addr, ScreenId::new_v4(), "scroll-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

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

    let received = framing::decode_udp(&buf[..n]).expect("decode");
    assert_eq!(received, expected);
}

#[tokio::test]
async fn keyboard_event_not_forwarded_via_udp() {
    // KeyEvent must NOT arrive via UDP — it goes over TCP only.
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let conn = Connection::connect_to(addr, ScreenId::new_v4(), "key-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

    // Send a keyboard event (should be dropped by forwarder) then a mouse event (should arrive)
    event_tx.send(Message::KeyEvent {
        code: 4,
        pressed: true,
        modifiers: vel_core::Modifiers::default(),
    }).await.unwrap();
    event_tx.send(Message::MouseMove { x: 1.0, y: 2.0 }).await.unwrap();

    let mut buf = vec![0u8; 256];
    let n = tokio::time::timeout(
        Duration::from_millis(300),
        conn.udp.recv(&mut buf),
    )
    .await
    .expect("timed out")
    .expect("recv");

    let received = framing::decode_udp(&buf[..n]).expect("decode");
    // The first (and only) UDP packet is the MouseMove, not the KeyEvent
    assert!(matches!(received, Message::MouseMove { .. }));
}

#[tokio::test]
async fn second_client_does_not_steal_active_peer() {
    // First connected client stays active; second client's events are not forwarded to it.
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

    let first = Connection::connect_to(addr, ScreenId::new_v4(), "first")
        .await
        .expect("first connect");
    tokio::time::sleep(Duration::from_millis(30)).await;

    let _second = Connection::connect_to(addr, ScreenId::new_v4(), "second")
        .await
        .expect("second connect");
    tokio::time::sleep(Duration::from_millis(30)).await;

    let expected = Message::MouseMove { x: 5.0, y: 6.0 };
    event_tx.send(expected.clone()).await.unwrap();

    // First client should receive it
    let mut buf = vec![0u8; 256];
    let n = tokio::time::timeout(
        Duration::from_millis(300),
        first.udp.recv(&mut buf),
    )
    .await
    .expect("timed out")
    .expect("recv");

    let received = framing::decode_udp(&buf[..n]).expect("decode");
    assert_eq!(received, expected);
}
