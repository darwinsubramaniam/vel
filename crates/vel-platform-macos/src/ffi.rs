// Raw C declarations for CoreGraphics, CoreFoundation, and ApplicationServices.
// All types are defined here to avoid conflicts with partial crate wrappers.

use std::ffi::c_void;

// ── Opaque types ─────────────────────────────────────────────────────────────

pub enum CGEventOpaque {}
pub type CGEventRef = *mut CGEventOpaque;

pub enum CGEventTapProxyOpaque {}
pub type CGEventTapProxy = *mut CGEventTapProxyOpaque;

pub enum CFMachPortOpaque {}
pub type CFMachPortRef = *mut CFMachPortOpaque;

pub enum CFRunLoopOpaque {}
pub type CFRunLoopRef = *mut CFRunLoopOpaque;

pub enum CFRunLoopSourceOpaque {}
pub type CFRunLoopSourceRef = *mut CFRunLoopSourceOpaque;

pub enum CGEventSourceOpaque {}
pub type CGEventSourceRef = *mut CGEventSourceOpaque;

// ── Geometry ─────────────────────────────────────────────────────────────────

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CGPoint {
    pub x: f64,
    pub y: f64,
}

impl CGPoint {
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
}

// ── CGEventMask ───────────────────────────────────────────────────────────────

pub type CGEventMask = u64;

pub const fn cg_mask(event_type: u32) -> CGEventMask {
    1u64 << event_type
}

// ── Event type constants ──────────────────────────────────────────────────────

pub const CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
pub const CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
pub const CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
pub const CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
pub const CG_EVENT_MOUSE_MOVED: u32 = 5;
pub const CG_EVENT_KEY_DOWN: u32 = 10;
pub const CG_EVENT_KEY_UP: u32 = 11;
pub const CG_EVENT_SCROLL_WHEEL: u32 = 22;
pub const CG_EVENT_OTHER_MOUSE_DOWN: u32 = 25;
pub const CG_EVENT_OTHER_MOUSE_UP: u32 = 26;

// ── Event tap constants ───────────────────────────────────────────────────────

/// Tap at the HID (hardware) level — catches events before any app sees them.
pub const KCG_HID_EVENT_TAP: u32 = 0;
/// Insert at the head of the event pipeline (allows swallowing).
pub const KCG_HEAD_INSERT_EVENT_TAP: u32 = 0;
/// Default tap — can modify or swallow events.
pub const KCG_EVENT_TAP_OPTION_DEFAULT: u32 = 0;

// ── Event field constants (for CGEventGetIntegerValueField) ───────────────────

pub const KCG_KEYBOARD_EVENT_KEYCODE: i32 = 9;
pub const KCG_MOUSE_EVENT_BUTTON_NUMBER: i32 = 3;
pub const KCG_SCROLL_WHEEL_EVENT_DELTA_AXIS1: i32 = 11;
pub const KCG_SCROLL_WHEEL_EVENT_DELTA_AXIS2: i32 = 12;

// ── Modifier flag masks (CGEventFlags) ────────────────────────────────────────

pub const KCG_EVENT_FLAG_SHIFT: u64 = 0x0002_0000;
pub const KCG_EVENT_FLAG_CONTROL: u64 = 0x0004_0000;
pub const KCG_EVENT_FLAG_ALTERNATE: u64 = 0x0008_0000;
pub const KCG_EVENT_FLAG_COMMAND: u64 = 0x0010_0000;

// ── Event tap callback type ───────────────────────────────────────────────────

pub type CGEventTapCallBack = unsafe extern "C" fn(
    proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    user_info: *mut c_void,
) -> CGEventRef;

// ── CoreGraphics FFI ──────────────────────────────────────────────────────────

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: CGEventMask,
        callback: CGEventTapCallBack,
        user_info: *mut c_void,
    ) -> CFMachPortRef;

    pub fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);

    pub fn CGEventGetLocation(event: CGEventRef) -> CGPoint;

    // Display queries
    pub fn CGMainDisplayID() -> u32;
    pub fn CGDisplayPixelsWide(display: u32) -> usize;
    pub fn CGDisplayPixelsHigh(display: u32) -> usize;

    // Cursor warping
    pub fn CGWarpMouseCursorPosition(new_cursor_position: CGPoint);
    pub fn CGAssociateMouseAndMouseCursorPosition(connected: bool);

    pub fn CGEventGetIntegerValueField(event: CGEventRef, field: i32) -> i64;

    pub fn CGEventGetFlags(event: CGEventRef) -> u64;

    pub fn CGEventSetFlags(event: CGEventRef, flags: u64);

    pub fn CGEventPost(tap: u32, event: CGEventRef);

    pub fn CGEventCreateMouseEvent(
        source: CGEventSourceRef,
        mouse_type: u32,
        mouse_cursor_position: CGPoint,
        mouse_button: u32,
    ) -> CGEventRef;

    pub fn CGEventCreateKeyboardEvent(
        source: CGEventSourceRef,
        virtual_key: u16,
        key_down: bool,
    ) -> CGEventRef;

    // Release a CGEvent (CGEventRef is a CFTypeRef)
    pub fn CFRelease(cf: CGEventRef);
}

// ── CoreFoundation FFI ────────────────────────────────────────────────────────

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFMachPortCreateRunLoopSource(
        allocator: *const c_void,
        port: CFMachPortRef,
        order: i64,
    ) -> CFRunLoopSourceRef;

    pub fn CFRunLoopAddSource(
        rl: CFRunLoopRef,
        source: CFRunLoopSourceRef,
        mode: *const c_void,
    );

    pub fn CFRunLoopGetCurrent() -> CFRunLoopRef;

    pub fn CFRunLoopRun();

    pub static kCFRunLoopDefaultMode: *const c_void;
}

// ── ApplicationServices FFI ───────────────────────────────────────────────────

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    pub fn AXIsProcessTrusted() -> bool;
    /// Pass a CFDictionary with {kAXTrustedCheckOptionPrompt: kCFBooleanTrue} to show
    /// the system dialog that adds the app to the Accessibility list.
    pub fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
}
