// macOS platform layer.
// Requires Accessibility permission on both server (capture) and client (inject).
//
// Capture: CGEventTap  — intercepts HID events at the session level
// Inject:  CGEventPost — posts events into the HID event stream
// Clipboard: arboard   — wraps NSPasteboard

pub mod capture;
pub mod inject;
pub mod permissions;
