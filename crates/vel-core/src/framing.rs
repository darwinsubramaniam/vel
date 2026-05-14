use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::{Message, VelError, VelResult};

/// 4 MiB — generous ceiling for clipboard payloads.
const MAX_MESSAGE_BYTES: usize = 4 * 1024 * 1024;

/// Write a message to an async writer with a 4-byte LE length prefix.
pub async fn send<W: AsyncWrite + Unpin>(writer: &mut W, msg: &Message) -> VelResult<()> {
    let bytes = postcard::to_allocvec(msg).map_err(|e| VelError::Serialize(e.to_string()))?;
    writer.write_all(&(bytes.len() as u32).to_le_bytes()).await?;
    writer.write_all(&bytes).await?;
    Ok(())
}

/// Read a length-prefixed message from an async reader.
pub async fn recv<R: AsyncRead + Unpin>(reader: &mut R) -> VelResult<Message> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf).await?;
    let len = u32::from_le_bytes(len_buf) as usize;

    if len > MAX_MESSAGE_BYTES {
        return Err(VelError::Serialize(format!(
            "message too large: {len} bytes (max {MAX_MESSAGE_BYTES})"
        )));
    }

    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf).await?;
    postcard::from_bytes(&buf).map_err(|e| VelError::Serialize(e.to_string()))
}

/// Encode a message to bytes for UDP datagrams (no length prefix needed).
pub fn encode_udp(msg: &Message) -> VelResult<Vec<u8>> {
    postcard::to_allocvec(msg).map_err(|e| VelError::Serialize(e.to_string()))
}

/// Decode a message from a UDP datagram payload.
pub fn decode_udp(bytes: &[u8]) -> VelResult<Message> {
    postcard::from_bytes(bytes).map_err(|e| VelError::Serialize(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Message, Modifiers};
    use tokio::io::duplex;

    #[tokio::test]
    async fn roundtrip_key_event() {
        let (mut a, mut b) = duplex(1024);
        let msg = Message::KeyEvent {
            code: 42,
            pressed: true,
            modifiers: Modifiers { shift: true, ..Default::default() },
        };
        send(&mut a, &msg).await.unwrap();
        let got = recv(&mut b).await.unwrap();
        assert_eq!(msg, got);
    }

    #[tokio::test]
    async fn roundtrip_mouse_move() {
        let (mut a, mut b) = duplex(1024);
        let msg = Message::MouseMove { x: 0.5, y: 0.25 };
        send(&mut a, &msg).await.unwrap();
        assert_eq!(recv(&mut b).await.unwrap(), msg);
    }

    #[tokio::test]
    async fn roundtrip_clipboard() {
        let (mut a, mut b) = duplex(64 * 1024);
        let msg = Message::ClipboardSync {
            mime_type: "text/plain".into(),
            data: b"hello vel".to_vec(),
        };
        send(&mut a, &msg).await.unwrap();
        assert_eq!(recv(&mut b).await.unwrap(), msg);
    }

    #[tokio::test]
    async fn multiple_messages_sequential() {
        let (mut a, mut b) = duplex(4096);
        let msgs = vec![
            Message::Heartbeat,
            Message::MouseMove { x: 0.1, y: 0.2 },
            Message::KeyEvent { code: 1, pressed: false, modifiers: Default::default() },
        ];
        for m in &msgs {
            send(&mut a, m).await.unwrap();
        }
        for expected in &msgs {
            assert_eq!(&recv(&mut b).await.unwrap(), expected);
        }
    }

    #[tokio::test]
    async fn rejects_oversized_message() {
        let (mut a, mut b) = duplex(16);
        // Write a fake header claiming 5 MiB
        a.write_all(&(5u32 * 1024 * 1024).to_le_bytes()).await.unwrap();
        let result = recv(&mut b).await;
        assert!(matches!(result, Err(VelError::Serialize(_))));
    }

    #[test]
    fn udp_encode_decode_roundtrip() {
        let msg = Message::MouseMove { x: 0.75, y: 0.33 };
        let bytes = encode_udp(&msg).unwrap();
        assert_eq!(decode_udp(&bytes).unwrap(), msg);
    }

    #[test]
    fn udp_rejects_garbage() {
        assert!(decode_udp(b"not valid postcard").is_err());
    }
}
