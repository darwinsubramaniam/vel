use arboard::Clipboard;
use vel_core::{Message, VelError, VelResult};

/// Read the system clipboard and return a ClipboardSync message if text is present.
/// Returns Ok(None) if the clipboard is empty, unavailable, or contains non-text content.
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

/// Write a ClipboardSync message to the system clipboard.
/// Silently ignores unsupported mime types. Non-fatal on failure.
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
        // Non-ClipboardSync messages must be ignored without error
        let result = write_from_message(&Message::Heartbeat);
        assert!(result.is_ok());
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

    #[test]
    fn read_as_message_produces_text_plain() {
        // If clipboard is available and has text, message mime type is text/plain.
        // This test is informational — clipboard may be empty in CI.
        match read_as_message() {
            Ok(Some(Message::ClipboardSync { mime_type, .. })) => {
                assert_eq!(mime_type, "text/plain");
            }
            Ok(Some(other)) => panic!("expected ClipboardSync, got {other:?}"),
            Ok(None) => {} // empty clipboard — acceptable
            Err(e) => panic!("unexpected error: {e}"),
        }
    }

    #[test]
    fn roundtrip_write_then_read() {
        let content = "vel clipboard test — step 6";
        let msg = Message::ClipboardSync {
            mime_type: "text/plain".into(),
            data: content.as_bytes().to_vec(),
        };

        match write_from_message(&msg) {
            Ok(()) => {}
            Err(e) => {
                // Clipboard may be unavailable in headless CI — not a test failure
                eprintln!("clipboard write unavailable (CI?): {e}");
                return;
            }
        }

        match read_as_message() {
            Ok(Some(Message::ClipboardSync { data, .. })) => {
                assert_eq!(String::from_utf8(data).unwrap(), content);
            }
            Ok(Some(other)) => panic!("expected ClipboardSync, got {other:?}"),
            Ok(None) => eprintln!("clipboard empty after write — possible CI limitation"),
            Err(e) => panic!("unexpected error: {e}"),
        }
    }
}
