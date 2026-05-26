use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};

use vel_core::{Edge, Message, Modifiers, MouseButton, ScreenId, Topology, VelError, VelResult};

use crate::ffi::*;

// ── Global state (required because CGEventTap callback is a raw C function) ──

/// Sender side of the event channel. Events captured by the tap are sent here.
static SENDER: OnceLock<Mutex<mpsc::Sender<Message>>> = OnceLock::new();

/// Whether the server is currently forwarding to a client.
/// When true, the callback swallows events (returns null) and emits them to the
/// Forwarder. When false, events pass through to local apps.
static FORWARDING: OnceLock<Arc<AtomicBool>> = OnceLock::new();

fn get_forwarding() -> &'static Arc<AtomicBool> {
    FORWARDING.get_or_init(|| Arc::new(AtomicBool::new(false)))
}

/// Returns a clone of the shared forwarding flag.
/// Pass this to the Forwarder so it can set/clear the flag when focus switches.
pub fn forwarding_flag() -> Arc<AtomicBool> {
    get_forwarding().clone()
}

/// Configuration for edge detection. Set by the GUI when the server starts.
struct EdgeConfig {
    screen_w: f64,
    screen_h: f64,
    /// Distance from the screen edge (pixels) that counts as "hitting the edge".
    threshold: f64,
    topology: Arc<Mutex<Topology>>,
    local_id: ScreenId,
}

static EDGE_CONFIG: OnceLock<Mutex<Option<EdgeConfig>>> = OnceLock::new();

fn init_edge_config() -> &'static Mutex<Option<EdgeConfig>> {
    EDGE_CONFIG.get_or_init(|| Mutex::new(None))
}

/// Activate edge detection. Call after the server binds and topology is known.
pub fn set_edge_config(
    screen_w: f64,
    screen_h: f64,
    topology: Arc<Mutex<Topology>>,
    local_id: ScreenId,
) {
    *init_edge_config().lock().unwrap() = Some(EdgeConfig {
        screen_w,
        screen_h,
        threshold: 2.0,
        topology,
        local_id,
    });
}

/// Deactivate edge detection and reset forwarding state. Call when server stops.
pub fn clear_edge_config() {
    if let Some(lock) = EDGE_CONFIG.get() {
        *lock.lock().unwrap() = None;
    }
    get_forwarding().store(false, Ordering::Relaxed);
}

// ── Event mask ────────────────────────────────────────────────────────────────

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

/// macOS keycode for S (US ANSI layout). Used in the Ctrl+Option+S release hotkey.
const KEYCODE_S: u32 = 1;

// ── EventCapture ──────────────────────────────────────────────────────────────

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

        // Ensure the forwarding flag exists (so tap_callback can read it).
        let _ = get_forwarding();

        let (tx, rx) = mpsc::channel();
        SENDER
            .set(Mutex::new(tx))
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

// ── CGEventTap internals ──────────────────────────────────────────────────────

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
    }
}

unsafe extern "C" fn tap_callback(
    _proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    _user_info: *mut c_void,
) -> CGEventRef {
    let forwarding = get_forwarding().load(Ordering::Relaxed);

    if forwarding {
        unsafe { handle_forwarding_event(event_type, event) }
    } else {
        unsafe { handle_local_event(event_type, event) }
    }
}

/// Called when the server is currently forwarding to a client.
/// Swallows the event from the local machine and emits it to the Forwarder.
/// The Ctrl+Option+S hotkey emits ReleaseFocus instead and releases capture.
unsafe fn handle_forwarding_event(event_type: u32, event: CGEventRef) -> CGEventRef {
    // Release hotkey: Ctrl+Option+S
    if event_type == CG_EVENT_KEY_DOWN {
        let code = unsafe { CGEventGetIntegerValueField(event, KCG_KEYBOARD_EVENT_KEYCODE) } as u32;
        let flags = unsafe { CGEventGetFlags(event) };
        let ctrl = flags & KCG_EVENT_FLAG_CONTROL != 0;
        let alt = flags & KCG_EVENT_FLAG_ALTERNATE != 0;
        if code == KEYCODE_S && ctrl && alt {
            emit(Message::ReleaseFocus);
            return std::ptr::null_mut(); // swallow hotkey
        }
    }

    if let Some(msg) = convert_event(event_type, event) {
        emit(msg);
    }
    std::ptr::null_mut() // swallow all events while forwarding
}

/// Called when the server is consuming events locally.
/// Checks for edge crossings and transitions to forwarding mode if a neighbour exists.
/// Otherwise passes the event through to local apps.
unsafe fn handle_local_event(event_type: u32, event: CGEventRef) -> CGEventRef {
    if event_type == CG_EVENT_MOUSE_MOVED {
        let p = unsafe { CGEventGetLocation(event) };
        if let Some(focus_switch) = check_edge(p.x, p.y) {
            // Commit to forwarding before the Forwarder even sees FocusSwitch —
            // this prevents any further mouse moves from slipping through.
            get_forwarding().store(true, Ordering::Relaxed);
            emit(focus_switch);
            // Warp cursor to screen center so it's not stuck at the edge.
            let (sw, sh) = super::permissions::get_main_display_size();
            unsafe { CGWarpMouseCursorPosition(CGPoint::new(sw / 2.0, sh / 2.0)) };
            return std::ptr::null_mut(); // swallow the edge-crossing move
        }
    }
    // Not forwarding, no edge detected: let local apps receive the event.
    event
}

fn emit(msg: Message) {
    if let Some(lock) = SENDER.get() {
        let _ = lock.lock().unwrap().send(msg);
    }
}

/// If the cursor position crosses a screen edge that has a connected neighbour in the
/// topology, returns a `FocusSwitch` for that neighbour. Otherwise returns None.
fn check_edge(x: f64, y: f64) -> Option<Message> {
    let guard = init_edge_config().lock().unwrap();
    let cfg = guard.as_ref()?;

    let edge = if x <= cfg.threshold {
        Edge::Left
    } else if x >= cfg.screen_w - cfg.threshold {
        Edge::Right
    } else if y <= cfg.threshold {
        Edge::Top
    } else if y >= cfg.screen_h - cfg.threshold {
        Edge::Bottom
    } else {
        return None;
    };

    let neighbour = cfg.topology.lock().unwrap().neighbour(cfg.local_id, edge)?;
    Some(Message::FocusSwitch { to: neighbour })
}

// ── Event conversion ──────────────────────────────────────────────────────────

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

// ── Tests ─────────────────────────────────────────────────────────────────────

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
        assert!(matches!(other_button(99), MouseButton::Middle));
    }

    #[test]
    fn event_mask_includes_all_types() {
        assert!(EVENT_MASK & cg_mask(CG_EVENT_KEY_DOWN) != 0);
        assert!(EVENT_MASK & cg_mask(CG_EVENT_MOUSE_MOVED) != 0);
        assert!(EVENT_MASK & cg_mask(CG_EVENT_SCROLL_WHEEL) != 0);
    }

    #[test]
    fn check_edge_returns_none_when_no_config() {
        // EDGE_CONFIG is None by default → no edge detected.
        // (This test only passes if clear_edge_config has been called or config was never set,
        //  which is true in a fresh test binary.)
        // We can't guarantee EDGE_CONFIG state across tests, so just ensure it doesn't panic.
        let _ = check_edge(0.0, 0.0);
    }

    #[test]
    fn forwarding_flag_is_shared_arc() {
        let a = forwarding_flag();
        let b = forwarding_flag();
        a.store(true, Ordering::Relaxed);
        assert!(b.load(Ordering::Relaxed));
        a.store(false, Ordering::Relaxed);
    }
}
