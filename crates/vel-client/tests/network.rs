// Integration tests for Connection::run() — the client event loop.
// The Forwarder only routes events to a client after FocusSwitch sets active_screen.
//
// Because run() loops indefinitely, tests use tokio::time::timeout to cancel it
// after queued messages have been processed. Cancellation is clean — the TLS
// stream is dropped, causing the server session to see an IO error and exit too.

use std::net::SocketAddr;
use std::time::Duration;

use vel_core::{Message, Modifiers, MouseButton, ScreenId};
use vel_client::network::Connection;
use vel_server::network::Server;

async fn start_server() -> (u16, tokio::sync::mpsc::Sender<Message>) {
    let server = Server::bind(0).await.unwrap();
    let port = server.local_port();
    let tx = server.event_sender();
    tokio::spawn(async move { let _ = server.run().await; });
    tokio::time::sleep(Duration::from_millis(30)).await;
    (port, tx)
}

async fn connect(port: u16, client_id: ScreenId, name: &str) -> Connection {
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let conn = Connection::connect_to(addr, client_id, name).await.unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    conn
}

/// Prime the server to forward to `client_id`: sends FocusSwitch and waits for the
/// server to route it into the client's TCP write channel.
async fn activate(event_tx: &tokio::sync::mpsc::Sender<Message>, client_id: ScreenId) {
    event_tx.send(Message::FocusSwitch { to: client_id }).await.unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
}

#[tokio::test]
async fn run_handles_focus_switch() {
    let (port, event_tx) = start_server().await;
    let client_id = ScreenId::new_v4();
    let mut conn = connect(port, client_id, "focus-test").await;

    // Pre-queue FocusSwitch before starting run()
    activate(&event_tx, client_id).await;

    // run() will receive FocusSwitch (reads clipboard, sends ClipboardSync back if any)
    let _ = tokio::time::timeout(Duration::from_millis(200), conn.run()).await;
}

#[tokio::test]
async fn run_handles_key_event_via_tcp() {
    let (port, event_tx) = start_server().await;
    let client_id = ScreenId::new_v4();
    let mut conn = connect(port, client_id, "key-inject-test").await;

    activate(&event_tx, client_id).await;

    event_tx.send(Message::KeyEvent {
        code: 36,
        pressed: true,
        modifiers: Modifiers::default(),
    }).await.unwrap();
    event_tx.send(Message::KeyEvent {
        code: 36,
        pressed: false,
        modifiers: Modifiers::default(),
    }).await.unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;

    let _ = tokio::time::timeout(Duration::from_millis(200), conn.run()).await;
}

#[tokio::test]
async fn run_handles_mouse_button_via_tcp() {
    let (port, event_tx) = start_server().await;
    let client_id = ScreenId::new_v4();
    let mut conn = connect(port, client_id, "btn-inject-test").await;

    activate(&event_tx, client_id).await;

    event_tx.send(Message::MouseButton { button: MouseButton::Left, pressed: true })
        .await.unwrap();
    event_tx.send(Message::MouseButton { button: MouseButton::Right, pressed: false })
        .await.unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;

    let _ = tokio::time::timeout(Duration::from_millis(200), conn.run()).await;
}

#[tokio::test]
async fn run_handles_udp_mouse_move_and_scroll() {
    let (port, event_tx) = start_server().await;
    let client_id = ScreenId::new_v4();
    let mut conn = connect(port, client_id, "udp-inject-test").await;

    activate(&event_tx, client_id).await;

    // MouseMove and Scroll route via UDP
    event_tx.send(Message::MouseMove { x: 100.0, y: 200.0 }).await.unwrap();
    event_tx.send(Message::Scroll { delta_x: 0.0, delta_y: -2.0 }).await.unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;

    let _ = tokio::time::timeout(Duration::from_millis(200), conn.run()).await;
}

#[tokio::test]
async fn run_handles_clipboard_sync_from_server() {
    let (port, event_tx) = start_server().await;
    let client_id = ScreenId::new_v4();
    let mut conn = connect(port, client_id, "clipboard-inject-test").await;

    activate(&event_tx, client_id).await;

    event_tx.send(Message::ClipboardSync {
        mime_type: "text/plain".into(),
        data: b"vel run test clipboard".to_vec(),
    }).await.unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;

    let _ = tokio::time::timeout(Duration::from_millis(200), conn.run()).await;
}

#[tokio::test]
async fn send_udp_and_recv_udp() {
    let (port, event_tx) = start_server().await;
    let client_id = ScreenId::new_v4();
    let conn = connect(port, client_id, "udp-direct-test").await;

    // send_udp: encodes and sends to server (server ignores arbitrary UDPs, but the path runs)
    conn.send_udp(&Message::MouseMove { x: 3.0, y: 7.0 })
        .await
        .expect("send_udp failed");

    // recv_udp: the client UDP socket is connect()ed to the server, so we must have the
    // SERVER send a UDP datagram. Activate routing then send a MouseMove.
    activate(&event_tx, client_id).await;
    event_tx.send(Message::MouseMove { x: 5.0, y: 6.0 }).await.unwrap();

    let got = tokio::time::timeout(Duration::from_millis(300), conn.recv_udp())
        .await
        .expect("recv_udp timed out")
        .expect("recv_udp error");
    assert!(matches!(got, Message::MouseMove { .. }));
}

#[tokio::test]
async fn send_tcp_and_recv_tcp_directly() {
    let (port, _tx) = start_server().await;
    let mut conn = connect(port, ScreenId::new_v4(), "tcp-direct-test").await;

    // send_tcp + recv_tcp: server echoes Heartbeat
    conn.send_tcp(&Message::Heartbeat).await.expect("send_tcp failed");
    let reply = tokio::time::timeout(Duration::from_millis(300), conn.recv_tcp())
        .await
        .expect("recv_tcp timed out")
        .expect("recv_tcp error");
    assert_eq!(reply, Message::Heartbeat);
}
