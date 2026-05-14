use std::ffi::c_void;
use std::sync::{OnceLock, mpsc};

use vel_core::{Message, Modifiers, MouseButton, VelError, VelResult};

use crate::ffi::*;

// Global channel sender — the CGEventTap callback is a raw C function,
// so we use a process-global to communicate with Rust-land.
static SENDER: OnceLock<std::sync::Mutex<mpsc::Sender<Message>>> = OnceLock::new();

/// Mask covering all event types vel needs to forward.
const EVENT_MASK: CGEventMask = cg_mask(CG_EVENT_LEFT_MOUSE_DOWN)
    | cg_mask(CG_EVENT_LEFT_MOUSE_UP)
    | cg_mask(CG_EVENT_RIGHT_MOUSE_DOWN)
    | cg_mask(CG_EVENT_RIGHT_MOUSE_UP)
    | cg_mask(CG_EVENT_MOUSE_MOVED)
    | cg_mask(CG_EVENT_KEY_DOWN)
    | cg_mask(CG_EVENT_KEY_UP)
    | cg_mask(CG_EVENT_SCROLL_WHEEL)
    | cg_mask(CG_EVENT_OTHER_MOUSE_DOWN)
    | cg_mask(CG_EVENT_OTHER_MOUSE_UP);

/// Captures keyboard and mouse events globally via CGEventTap.
///
/// Requires Accessibility permission. Call [`crate::permissions::is_trusted`]
/// before constructing. Events are delivered through [`EventCapture::recv`].
pub struct EventCapture {
    rx: mpsc::Receiver<Message>,
}

impl EventCapture {
    pub fn start() -> VelResult<Self> {
        if !crate::permissions::is_trusted() {
            return Err(VelError::PermissionDenied(
                "Accessibility permission required — grant in System Settings → Privacy → Accessibility".into(),
            ));
        }

        let (tx, rx) = mpsc::channel();
        SENDER
            .set(std::sync::Mutex::new(tx))
            .map_err(|_| VelError::Platform("EventCapture is already running".into()))?;

        std::thread::Builder::new()
            .name("vel-event-tap".into())
            .spawn(|| unsafe { run_tap() })
            .map_err(VelError::Io)?;

        Ok(Self { rx })
    }

    /// Block until the next captured event.
    pub fn recv(&self) -> Option<Message> {
        self.rx.recv().ok()
    }

    /// Non-blocking poll.
    pub fn try_recv(&self) -> Option<Message> {
        self.rx.try_recv().ok()
    }
}

unsafe fn run_tap() {
    let tap = unsafe {
        CGEventTapCreate(
            KCG_HID_EVENT_TAP,
            KCG_HEAD_INSERT_EVENT_TAP,
            KCG_EVENT_TAP_OPTION_DEFAULT,
            EVENT_MASK,
            tap_callback,
            std::ptr::null_mut(),
        )
    };

    if tap.is_null() {
        tracing::error!("CGEventTapCreate returned null — Accessibility permission likely missing");
        return;
    }

    unsafe {
        let source = CFMachPortCreateRunLoopSource(std::ptr::null(), tap, 0);
        let rl = CFRunLoopGetCurrent();
        CFRunLoopAddSource(rl, source, kCFRunLoopDefaultMode);
        CGEventTapEnable(tap, true);
        tracing::info!("CGEventTap active");
        CFRunLoopRun();
        // CFRunLoopRun blocks until the run loop is stopped.
    }
}

unsafe extern "C" fn tap_callback(
    _proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    _user_info: *mut c_void,
) -> CGEventRef {
    if let Some(msg) = convert_event(event_type, event) {
        if let Some(lock) = SENDER.get() {
            let _ = lock.lock().unwrap().send(msg);
        }
    }
    // Return the event unmodified. To swallow (drop), return null instead.
    event
}

/// Swallow the event instead of forwarding it to the local machine.
/// Used by the server when a client is active — local apps must not
/// also receive the keystrokes and mouse movements.
pub unsafe fn swallow(_event: CGEventRef) -> CGEventRef {
    std::ptr::null_mut()
}

pub(crate) fn convert_event(event_type: u32, event: CGEventRef) -> Option<Message> {
    unsafe {
        match event_type {
            t if t == CG_EVENT_MOUSE_MOVED => {
                let p = CGEventGetLocation(event);
                Some(Message::MouseMove { x: p.x as f32, y: p.y as f32 })
            }
            t if t == CG_EVENT_LEFT_MOUSE_DOWN => {
                Some(Message::MouseButton { button: MouseButton::Left, pressed: true })
            }
            t if t == CG_EVENT_LEFT_MOUSE_UP => {
                Some(Message::MouseButton { button: MouseButton::Left, pressed: false })
            }
            t if t == CG_EVENT_RIGHT_MOUSE_DOWN => {
                Some(Message::MouseButton { button: MouseButton::Right, pressed: true })
            }
            t if t == CG_EVENT_RIGHT_MOUSE_UP => {
                Some(Message::MouseButton { button: MouseButton::Right, pressed: false })
            }
            t if t == CG_EVENT_OTHER_MOUSE_DOWN => {
                let n = CGEventGetIntegerValueField(event, KCG_MOUSE_EVENT_BUTTON_NUMBER);
                Some(Message::MouseButton { button: other_button(n), pressed: true })
            }
            t if t == CG_EVENT_OTHER_MOUSE_UP => {
                let n = CGEventGetIntegerValueField(event, KCG_MOUSE_EVENT_BUTTON_NUMBER);
                Some(Message::MouseButton { button: other_button(n), pressed: false })
            }
            t if t == CG_EVENT_KEY_DOWN => {
                let code = CGEventGetIntegerValueField(event, KCG_KEYBOARD_EVENT_KEYCODE) as u32;
                let flags = CGEventGetFlags(event);
                Some(Message::KeyEvent { code, pressed: true, modifiers: flags_to_modifiers(flags) })
            }
            t if t == CG_EVENT_KEY_UP => {
                let code = CGEventGetIntegerValueField(event, KCG_KEYBOARD_EVENT_KEYCODE) as u32;
                let flags = CGEventGetFlags(event);
                Some(Message::KeyEvent { code, pressed: false, modifiers: flags_to_modifiers(flags) })
            }
            t if t == CG_EVENT_SCROLL_WHEEL => {
                let dy = CGEventGetIntegerValueField(event, KCG_SCROLL_WHEEL_EVENT_DELTA_AXIS1) as f32;
                let dx = CGEventGetIntegerValueField(event, KCG_SCROLL_WHEEL_EVENT_DELTA_AXIS2) as f32;
                Some(Message::Scroll { delta_x: dx, delta_y: dy })
            }
            _ => None,
        }
    }
}

fn other_button(n: i64) -> MouseButton {
    match n {
        2 => MouseButton::Middle,
        3 => MouseButton::Back,
        4 => MouseButton::Forward,
        _ => MouseButton::Middle,
    }
}

pub(crate) fn flags_to_modifiers(flags: u64) -> Modifiers {
    Modifiers {
        shift: flags & KCG_EVENT_FLAG_SHIFT != 0,
        ctrl:  flags & KCG_EVENT_FLAG_CONTROL != 0,
        alt:   flags & KCG_EVENT_FLAG_ALTERNATE != 0,
        meta:  flags & KCG_EVENT_FLAG_COMMAND != 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_flag_only() {
        let m = flags_to_modifiers(KCG_EVENT_FLAG_SHIFT);
        assert!(m.shift);
        assert!(!m.ctrl && !m.alt && !m.meta);
    }

    #[test]
    fn all_modifiers() {
        let flags = KCG_EVENT_FLAG_SHIFT
            | KCG_EVENT_FLAG_CONTROL
            | KCG_EVENT_FLAG_ALTERNATE
            | KCG_EVENT_FLAG_COMMAND;
        let m = flags_to_modifiers(flags);
        assert!(m.shift && m.ctrl && m.alt && m.meta);
    }

    #[test]
    fn no_modifiers() {
        let m = flags_to_modifiers(0);
        assert!(!m.shift && !m.ctrl && !m.alt && !m.meta);
    }

    #[test]
    fn other_button_mapping() {
        assert!(matches!(other_button(2), MouseButton::Middle));
        assert!(matches!(other_button(3), MouseButton::Back));
        assert!(matches!(other_button(4), MouseButton::Forward));
        assert!(matches!(other_button(99), MouseButton::Middle)); // unknown → middle
    }

    #[test]
    fn event_mask_includes_all_types() {
        assert!(EVENT_MASK & cg_mask(CG_EVENT_KEY_DOWN) != 0);
        assert!(EVENT_MASK & cg_mask(CG_EVENT_MOUSE_MOVED) != 0);
        assert!(EVENT_MASK & cg_mask(CG_EVENT_SCROLL_WHEEL) != 0);
    }
}
