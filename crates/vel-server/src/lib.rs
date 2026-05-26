// Server: captures local input and forwards to connected clients.
// Phase 1 (macOS): input capture via vel-platform-macos (CGEventTap).
// Network: TCP for keyboard/clipboard/control, UDP for mouse movement.

pub mod clipboard;
pub mod forward;
pub mod network;
pub mod tls;

pub use network::{PeerRegistry, RegisteredPeer};
