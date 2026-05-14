// Integration test: full Hello handshake between server and client.
// Spins up a real TLS server on a random port, connects a real TLS client,
// verifies the Hello exchange completes correctly.

use std::net::SocketAddr;
use std::time::Duration;

use tokio_rustls::TlsConnector;
use rustls::pki_types::ServerName;
use vel_core::{Message, ScreenId, framing};
use vel_server::network::Server;
use vel_client::tls::make_client_tls;

#[tokio::test]
async fn hello_handshake_completes() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();

    tokio::spawn(server.run());

    // Brief pause so the accept loop is ready
    tokio::time::sleep(Duration::from_millis(30)).await;

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    let client_id = ScreenId::new_v4();

    let tcp = tokio::net::TcpStream::connect(addr).await.expect("tcp connect");
    let connector = TlsConnector::from(make_client_tls());
    let server_name = ServerName::try_from("vel.local").unwrap();
    let mut tls = connector.connect(server_name, tcp).await.expect("tls connect");

    // Client sends Hello
    framing::send(&mut tls, &Message::Hello {
        screen_id: client_id,
        name: "test-client".into(),
    })
    .await
    .expect("send hello");

    // Server responds with its own Hello
    let reply = framing::recv(&mut tls).await.expect("recv hello");
    assert!(matches!(reply, Message::Hello { .. }), "expected Hello reply, got {reply:?}");

    // Heartbeat round-trip
    framing::send(&mut tls, &Message::Heartbeat).await.expect("send heartbeat");
    let pong = framing::recv(&mut tls).await.expect("recv heartbeat");
    assert_eq!(pong, Message::Heartbeat);
}

#[tokio::test]
async fn multiple_clients_connect_independently() {
    let server = Server::bind(0).await.expect("server bind");
    let port = server.local_port();
    tokio::spawn(server.run());
    tokio::time::sleep(Duration::from_millis(30)).await;

    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

    // Connect two clients concurrently
    let connect = |name: &'static str| {
        let addr = addr;
        async move {
            let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
            let connector = TlsConnector::from(make_client_tls());
            let server_name = ServerName::try_from("vel.local").unwrap();
            let mut tls = connector.connect(server_name, tcp).await.unwrap();
            framing::send(&mut tls, &Message::Hello {
                screen_id: ScreenId::new_v4(),
                name: name.into(),
            }).await.unwrap();
            let reply = framing::recv(&mut tls).await.unwrap();
            assert!(matches!(reply, Message::Hello { .. }));
        }
    };

    tokio::join!(connect("client-a"), connect("client-b"));
}
