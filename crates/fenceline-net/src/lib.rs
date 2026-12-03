//! Rooms and networking for Fenceline: room codes, the wire protocol, the host's
//! authoritative session, the guest's view of it, and (in `transport`) iroh.

pub mod code;
pub mod guest;
pub mod host;
pub mod protocol;

pub use code::{CodeError, RoomCode};
pub use guest::{GuestState, Link, reconnect_delay};
pub use host::{Delivery, HostError, HostSession};
pub use protocol::{
    FrameError, Occupant, PlayerId, Refusal, SeatInfo, Snapshot, Stage, ToGuest, ToHost, decode,
    encode,
};
pub mod transport;
