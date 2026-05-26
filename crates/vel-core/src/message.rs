use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub type ScreenId = Uuid;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Message {
    Hello { screen_id: ScreenId, name: String, udp_port: u16 },
    MouseMove { x: f32, y: f32 },
    MouseButton { button: MouseButton, pressed: bool },
    Scroll { delta_x: f32, delta_y: f32 },
    KeyEvent { code: u32, pressed: bool, modifiers: Modifiers },
    ClipboardSync { mime_type: String, data: Vec<u8> },
    FocusSwitch { to: ScreenId },
    ReleaseFocus,
    Heartbeat,
    Disconnect,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub meta: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_roundtrip_postcard() {
        let msg = Message::KeyEvent {
            code: 42,
            pressed: true,
            modifiers: Modifiers { shift: true, ..Default::default() },
        };
        let bytes = postcard::to_allocvec(&msg).unwrap();
        let decoded: Message = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(msg, decoded);
    }

    #[test]
    fn mouse_move_roundtrip_postcard() {
        let msg = Message::MouseMove { x: 0.5, y: 0.75 };
        let bytes = postcard::to_allocvec(&msg).unwrap();
        let decoded: Message = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(msg, decoded);
    }

    #[test]
    fn clipboard_sync_roundtrip() {
        let msg = Message::ClipboardSync {
            mime_type: "text/plain".into(),
            data: b"hello vel".to_vec(),
        };
        let bytes = postcard::to_allocvec(&msg).unwrap();
        let decoded: Message = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(msg, decoded);
    }
}
