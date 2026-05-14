// Client: receives input events from server and injects them locally.
// Phase 1 (macOS): injection via vel-platform-macos (CGEventPost).

pub mod clipboard;
pub mod network;
pub mod tls;
