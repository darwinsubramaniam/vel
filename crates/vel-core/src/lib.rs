pub mod error;
pub mod framing;
pub mod message;
pub mod topology;

pub use error::{VelError, VelResult};
pub use message::{Message, Modifiers, MouseButton, ScreenId};
pub use topology::{Edge, Screen, Topology};

pub const DEFAULT_PORT: u16 = 12101;
pub const MDNS_SERVICE_TYPE: &str = "_vel._tcp.local.";
