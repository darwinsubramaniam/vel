// Integration tests: keyboard forwarding (TCP) end-to-end.
// Server receives synthetic KeyEvent/MouseButton via its event channel;
// client verifies they arrive over the TLS TCP connection.

use std::net::SocketAddr;
use std::time::Duration;

use vel_core::{Message, Modifiers, MouseButton, ScreenId};
use vel_server::network::Server;
use vel_client::network::Connection;

#[tokio::test]
async fn key_event_forwarded_to_client_via_tcp() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, ScreenId::new_v4(), "key-tcp-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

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

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, ScreenId::new_v4(), "key-release-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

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

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, ScreenId::new_v4(), "btn-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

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

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, ScreenId::new_v4(), "order-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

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

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, ScreenId::new_v4(), "hb-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

    // Heartbeat round-trip first (sequential — avoid ordering race with forwarded events)
    conn.send_tcp(&Message::Heartbeat).await.expect("send heartbeat");
    let reply = tokio::time::timeout(Duration::from_millis(300), conn.recv_tcp())
        .await.expect("timed out").expect("recv");
    assert_eq!(reply, Message::Heartbeat);

    // Then verify key forwarding still works after heartbeat
    let key = Message::KeyEvent { code: 9, pressed: true, modifiers: Modifiers::default() };
    event_tx.send(key.clone()).await.unwrap();
    let received = tokio::time::timeout(Duration::from_millis(300), conn.recv_tcp())
        .await.expect("timed out").expect("recv");
    assert_eq!(received, key);
}
