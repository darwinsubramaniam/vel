use thiserror::Error;

#[derive(Debug, Error)]
pub enum VelError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    Serialize(String),
    #[error("screen not found: {0}")]
    ScreenNotFound(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("unsupported platform")]
    UnsupportedPlatform,
    #[error("connection closed")]
    ConnectionClosed,
    #[error("platform error: {0}")]
    Platform(String),
}

pub type VelResult<T> = Result<T, VelError>;
