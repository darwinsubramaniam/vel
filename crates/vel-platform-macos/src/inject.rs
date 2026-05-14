use vel_core::{Message, MouseButton, Modifiers, VelResult};

use crate::ffi::*;

/// Inject a vel message as a synthetic input event on this machine.
/// Used by the client to replay events received from the server.
pub fn inject(msg: &Message) -> VelResult<()> {
    match msg {
        Message::MouseMove { x, y } => {
            let pos = CGPoint::new(*x as f64, *y as f64);
            let ev = unsafe { CGEventCreateMouseEvent(std::ptr::null_mut(), CG_EVENT_MOUSE_MOVED, pos, 0) };
            unsafe { post_and_release(ev) };
        }

        Message::MouseButton { button, pressed } => {
            let (down, up, num) = button_params(button);
            let event_type = if *pressed { down } else { up };
            let pos = CGPoint::new(0.0, 0.0);
            let ev = unsafe { CGEventCreateMouseEvent(std::ptr::null_mut(), event_type, pos, num) };
            unsafe { post_and_release(ev) };
        }

        Message::KeyEvent { code, pressed, modifiers } => {
            let ev = unsafe { CGEventCreateKeyboardEvent(std::ptr::null_mut(), *code as u16, *pressed) };
            if !ev.is_null() {
                unsafe {
                    CGEventSetFlags(ev, modifiers_to_flags(modifiers));
                    post_and_release(ev);
                }
            }
        }

        Message::Scroll { delta_x: _, delta_y: _ } => {
            // Scroll injection requires CGEventCreateScrollWheelEvent2.
            // Deferred to Step 5.
        }

        _ => {}
    }
    Ok(())
}

unsafe fn post_and_release(ev: CGEventRef) {
    if !ev.is_null() {
        unsafe {
            CGEventPost(KCG_HID_EVENT_TAP, ev);
            CFRelease(ev);
        }
    }
}

fn button_params(button: &MouseButton) -> (u32, u32, u32) {
    match button {
        MouseButton::Left    => (CG_EVENT_LEFT_MOUSE_DOWN,  CG_EVENT_LEFT_MOUSE_UP,   0),
        MouseButton::Right   => (CG_EVENT_RIGHT_MOUSE_DOWN, CG_EVENT_RIGHT_MOUSE_UP,  1),
        MouseButton::Middle  => (CG_EVENT_OTHER_MOUSE_DOWN, CG_EVENT_OTHER_MOUSE_UP,  2),
        MouseButton::Back    => (CG_EVENT_OTHER_MOUSE_DOWN, CG_EVENT_OTHER_MOUSE_UP,  3),
        MouseButton::Forward => (CG_EVENT_OTHER_MOUSE_DOWN, CG_EVENT_OTHER_MOUSE_UP,  4),
    }
}

fn modifiers_to_flags(m: &Modifiers) -> u64 {
    let mut f = 0u64;
    if m.shift { f |= KCG_EVENT_FLAG_SHIFT; }
    if m.ctrl  { f |= KCG_EVENT_FLAG_CONTROL; }
    if m.alt   { f |= KCG_EVENT_FLAG_ALTERNATE; }
    if m.meta  { f |= KCG_EVENT_FLAG_COMMAND; }
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use vel_core::Modifiers;

    #[test]
    fn modifiers_roundtrip() {
        let m = Modifiers { shift: true, ctrl: false, alt: true, meta: false };
        let f = modifiers_to_flags(&m);
        assert!(f & KCG_EVENT_FLAG_SHIFT != 0);
        assert!(f & KCG_EVENT_FLAG_CONTROL == 0);
        assert!(f & KCG_EVENT_FLAG_ALTERNATE != 0);
        assert!(f & KCG_EVENT_FLAG_COMMAND == 0);
    }

    #[test]
    fn no_modifiers_zero_flags() {
        assert_eq!(modifiers_to_flags(&Modifiers::default()), 0);
    }

    #[test]
    fn all_modifiers_all_flags() {
        let m = Modifiers { shift: true, ctrl: true, alt: true, meta: true };
        let f = modifiers_to_flags(&m);
        assert!(f & KCG_EVENT_FLAG_SHIFT != 0);
        assert!(f & KCG_EVENT_FLAG_CONTROL != 0);
        assert!(f & KCG_EVENT_FLAG_ALTERNATE != 0);
        assert!(f & KCG_EVENT_FLAG_COMMAND != 0);
    }

    #[test]
    fn button_params_left() {
        let (down, up, num) = button_params(&MouseButton::Left);
        assert_eq!(down, CG_EVENT_LEFT_MOUSE_DOWN);
        assert_eq!(up, CG_EVENT_LEFT_MOUSE_UP);
        assert_eq!(num, 0);
    }

    #[test]
    fn button_params_right() {
        let (down, up, num) = button_params(&MouseButton::Right);
        assert_eq!(down, CG_EVENT_RIGHT_MOUSE_DOWN);
        assert_eq!(up, CG_EVENT_RIGHT_MOUSE_UP);
        assert_eq!(num, 1);
    }
}
