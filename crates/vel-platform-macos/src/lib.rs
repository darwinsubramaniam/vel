pub mod capture;
pub mod ffi;
pub mod inject;
pub mod permissions;

pub use capture::{EventCapture, clear_edge_config, forwarding_flag, set_edge_config};
pub use inject::inject;
pub use permissions::is_trusted;
#[cfg(target_os = "macos")]
pub use permissions::{get_main_display_size, request_accessibility};
