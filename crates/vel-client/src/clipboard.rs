use arboard::Clipboard;
use vel_core::{Message, VelError, VelResult};

pub fn read_as_message() -> VelResult<Option<Message>> {
    let mut board = match Clipboard::new() {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!("clipboard unavailable: {e}");
            return Ok(None);
        }
    };

    match board.get_text() {
        Ok(text) if !text.is_empty() => Ok(Some(Message::ClipboardSync {
            mime_type: "text/plain".into(),
            data: text.into_bytes(),
        })),
        Ok(_) => Ok(None),
        Err(arboard::Error::ContentNotAvailable) => Ok(None),
        Err(e) => {
            tracing::warn!("clipboard read error: {e}");
            Ok(None)
        }
    }
}

pub fn write_from_message(msg: &Message) -> VelResult<()> {
    let Message::ClipboardSync { mime_type, data } = msg else {
        return Ok(());
    };

    if mime_type != "text/plain" {
        tracing::warn!(%mime_type, "unsupported clipboard mime type — skipping");
        return Ok(());
    }

    let text = std::str::from_utf8(data)
        .map_err(|e| VelError::Platform(format!("clipboard data not valid UTF-8: {e}")))?;

    let mut board = Clipboard::new()
        .map_err(|e| VelError::Platform(format!("clipboard init: {e}")))?;

    board
        .set_text(text)
        .map_err(|e| VelError::Platform(format!("clipboard write: {e}")))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_from_non_clipboard_message_is_noop() {
        assert!(write_from_message(&Message::Heartbeat).is_ok());
    }

    #[test]
    fn write_from_unsupported_mime_is_noop() {
        let msg = Message::ClipboardSync {
            mime_type: "image/png".into(),
            data: b"\x89PNG\r\n".to_vec(),
        };
        assert!(write_from_message(&msg).is_ok());
    }

    #[test]
    fn write_non_utf8_data_returns_error() {
        let msg = Message::ClipboardSync {
            mime_type: "text/plain".into(),
            data: vec![0xFF, 0xFE, 0xFD],
        };
        assert!(write_from_message(&msg).is_err());
    }
}
