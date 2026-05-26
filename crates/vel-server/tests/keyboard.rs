// Integration tests: keyboard forwarding (TCP) end-to-end.
// Server receives synthetic KeyEvent/MouseButton via its event channel;
// client verifies they arrive over the TLS TCP connection.
//
// The Forwarder only routes events when an active screen is set via FocusSwitch.
// Each test must send FocusSwitch before expecting forwarded events.

use std::net::SocketAddr;
use std::time::Duration;

use vel_core::{Message, Modifiers, MouseButton, ScreenId};
use vel_server::network::Server;
use vel_client::network::Connection;

async fn focus(event_tx: &tokio::sync::mpsc::Sender<Message>, conn: &mut Connection, client_id: ScreenId) {
    event_tx.send(Message::FocusSwitch { to: client_id }).await.unwrap();
    // Consume the FocusSwitch that the server forwards to the client over TCP.
    tokio::time::timeout(Duration::from_millis(200), conn.recv_tcp())
        .await
        .expect("timed out waiting for FocusSwitch ack")
        .expect("recv error");
}

#[tokio::test]
async fn key_event_forwarded_to_client_via_tcp() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "key-tcp-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;
    focus(&event_tx, &mut conn, client_id).await;

    let expected = Message::KeyEvent {
        code: 13,
        pressed: true,
        modifiers: Modifiers { shift: true, ..Default::default() },
    };
    event_tx.send(expected.clone()).await.expect("send key event");

    let received = tokio::time::timeout(
        Duration::from_millis(300),
        conn.recv_tcp(),
    )
    .await
    .expect("timed out waiting for TCP message")
    .expect("recv error");

    assert_eq!(received, expected);
}

#[tokio::test]
async fn key_release_forwarded_via_tcp() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "key-release-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;
    focus(&event_tx, &mut conn, client_id).await;

    let expected = Message::KeyEvent {
        code: 53,
        pressed: false,
        modifiers: Modifiers::default(),
    };
    event_tx.send(expected.clone()).await.unwrap();

    let received = tokio::time::timeout(
        Duration::from_millis(300),
        conn.recv_tcp(),
    )
    .await
    .expect("timed out")
    .expect("recv");

    assert_eq!(received, expected);
}

#[tokio::test]
async fn mouse_button_forwarded_via_tcp() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "btn-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;
    focus(&event_tx, &mut conn, client_id).await;

    let expected = Message::MouseButton { button: MouseButton::Right, pressed: true };
    event_tx.send(expected.clone()).await.unwrap();

    let received = tokio::time::timeout(
        Duration::from_millis(300),
        conn.recv_tcp(),
    )
    .await
    .expect("timed out")
    .expect("recv");

    assert_eq!(received, expected);
}

#[tokio::test]
async fn multiple_key_events_arrive_in_order() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "order-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;
    focus(&event_tx, &mut conn, client_id).await;

    let events = vec![
        Message::KeyEvent { code: 1, pressed: true,  modifiers: Modifiers::default() },
        Message::KeyEvent { code: 2, pressed: false, modifiers: Modifiers::default() },
        Message::KeyEvent { code: 3, pressed: true,  modifiers: Modifiers::default() },
    ];

    for e in &events {
        event_tx.send(e.clone()).await.unwrap();
    }

    for expected in &events {
        let received = tokio::time::timeout(
            Duration::from_millis(300),
            conn.recv_tcp(),
        )
        .await
        .expect("timed out")
        .expect("recv");
        assert_eq!(&received, expected);
    }
}

#[tokio::test]
async fn heartbeat_works_alongside_keyboard_forwarding() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "hb-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

    // Heartbeat round-trip first (before focus switch — server always handles heartbeats)
    conn.send_tcp(&Message::Heartbeat).await.expect("send heartbeat");
    let reply = tokio::time::timeout(Duration::from_millis(300), conn.recv_tcp())
        .await.expect("timed out").expect("recv");
    assert_eq!(reply, Message::Heartbeat);

    // Activate forwarding, then verify key forwarding works.
    focus(&event_tx, &mut conn, client_id).await;

    let key = Message::KeyEvent { code: 9, pressed: true, modifiers: Modifiers::default() };
    event_tx.send(key.clone()).await.unwrap();
    let received = tokio::time::timeout(Duration::from_millis(300), conn.recv_tcp())
        .await.expect("timed out").expect("recv");
    assert_eq!(received, key);
}
