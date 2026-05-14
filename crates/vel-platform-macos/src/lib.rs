pub mod capture;
pub mod ffi;
pub mod inject;
pub mod permissions;

pub use capture::EventCapture;
pub use inject::inject;
pub use permissions::is_trusted;
