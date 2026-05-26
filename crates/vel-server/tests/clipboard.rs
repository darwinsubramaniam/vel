// Integration tests: ClipboardSync message routing end-to-end.
// Tests verify the full pipeline: server event channel → TCP → client recv,
// and client send → TCP → server session (clipboard write).
// These tests do NOT require actual clipboard access — they test message routing only.
//
// The Forwarder only routes events when an active screen is set. Each test that
// sends server→client must first send FocusSwitch so the Forwarder routes to the peer.

use std::net::SocketAddr;
use std::time::Duration;

use vel_core::{Message, ScreenId};
use vel_server::network::Server;
use vel_client::network::Connection;

#[tokio::test]
async fn clipboard_sync_routed_from_server_to_client_via_tcp() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "clip-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

    // Switch focus to client so the Forwarder routes TCP messages to it.
    event_tx.send(Message::FocusSwitch { to: client_id }).await.expect("focus switch");
    // Give forwarder time to process FocusSwitch (FocusSwitch itself is forwarded over TCP).
    let _focus_msg = tokio::time::timeout(Duration::from_millis(200), conn.recv_tcp())
        .await
        .expect("timed out waiting for FocusSwitch")
        .expect("recv error");

    let expected = Message::ClipboardSync {
        mime_type: "text/plain".into(),
        data: b"hello from server clipboard".to_vec(),
    };
    event_tx.send(expected.clone()).await.expect("send clipboard");

    let received = tokio::time::timeout(
        Duration::from_millis(300),
        conn.recv_tcp(),
    )
    .await
    .expect("timed out waiting for ClipboardSync")
    .expect("recv error");

    assert_eq!(received, expected);
}

#[tokio::test]
async fn clipboard_sync_sent_from_client_to_server() {
    // Client sends ClipboardSync; server session receives it (and attempts to write to clipboard).
    // We verify the TCP round-trip completes without error (clipboard write may be a no-op in CI).
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, ScreenId::new_v4(), "clip-client-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

    let sync = Message::ClipboardSync {
        mime_type: "text/plain".into(),
        data: b"hello from client clipboard".to_vec(),
    };
    conn.send_tcp(&sync).await.expect("send clipboard from client");

    // Verify connection is still alive by completing a heartbeat round-trip
    conn.send_tcp(&Message::Heartbeat).await.expect("send heartbeat");
    let reply = tokio::time::timeout(Duration::from_millis(300), conn.recv_tcp())
        .await
        .expect("timed out")
        .expect("recv");
    assert_eq!(reply, Message::Heartbeat);
}

#[tokio::test]
async fn clipboard_sync_not_forwarded_via_udp() {
    // ClipboardSync must go via TCP only, never UDP.
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "clip-udp-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

    // Activate forwarding to this client.
    event_tx.send(Message::FocusSwitch { to: client_id }).await.unwrap();
    let _focus_msg = tokio::time::timeout(Duration::from_millis(200), conn.recv_tcp())
        .await
        .expect("timed out waiting for FocusSwitch ack")
        .expect("recv");

    // Send ClipboardSync (should go TCP) then a MouseMove (should go UDP)
    event_tx.send(Message::ClipboardSync {
        mime_type: "text/plain".into(),
        data: b"should not appear on UDP".to_vec(),
    }).await.unwrap();
    event_tx.send(Message::MouseMove { x: 9.0, y: 9.0 }).await.unwrap();

    // Only the MouseMove should arrive on UDP
    let mut buf = vec![0u8; 256];
    let n = tokio::time::timeout(
        Duration::from_millis(300),
        conn.udp.recv(&mut buf),
    )
    .await
    .expect("timed out waiting for UDP")
    .expect("recv");

    let msg = vel_core::framing::decode_udp(&buf[..n]).unwrap();
    assert!(matches!(msg, Message::MouseMove { .. }), "unexpected UDP message: {msg:?}");
}

#[tokio::test]
async fn multiple_clipboard_syncs_arrive_in_order() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    let event_tx = server.event_sender();

    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let client_id = ScreenId::new_v4();
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let mut conn = Connection::connect_to(addr, client_id, "clip-order-test")
        .await
        .expect("client connect");

    tokio::time::sleep(Duration::from_millis(30)).await;

    // Activate forwarding to this client.
    event_tx.send(Message::FocusSwitch { to: client_id }).await.unwrap();
    let _focus_msg = tokio::time::timeout(Duration::from_millis(200), conn.recv_tcp())
        .await
        .expect("timed out waiting for FocusSwitch ack")
        .expect("recv");

    let syncs = vec![
        Message::ClipboardSync { mime_type: "text/plain".into(), data: b"first".to_vec() },
        Message::ClipboardSync { mime_type: "text/plain".into(), data: b"second".to_vec() },
        Message::ClipboardSync { mime_type: "text/plain".into(), data: b"third".to_vec() },
    ];

    for s in &syncs {
        event_tx.send(s.clone()).await.unwrap();
    }

    for expected in &syncs {
        let received = tokio::time::timeout(Duration::from_millis(300), conn.recv_tcp())
            .await
            .expect("timed out")
            .expect("recv");
        assert_eq!(&received, expected);
    }
}
