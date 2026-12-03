use fenceline_core::game::{Action, Event, Game, Player, Rejection};
use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u8 = 1;
pub const MAX_FRAME_LEN: usize = 64 * 1024;
pub const MAX_NAME_LEN: usize = 20;

/// A device's long-lived identity: its iroh endpoint id.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlayerId(pub [u8; 32]);

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ToHost {
    Join { name: String, proof: [u8; 32] },
    Act(Action),
    Leave,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum ToGuest {
    Snapshot(Snapshot),
    Rejected(Rejection),
    Refused(Refusal),
    Closed,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    WrongCode,
    TableFull,
    GameInProgress,
    InvalidName,
    Removed,
}

/// Everything a player needs to draw the table. The board has no hidden information, so
/// every seat gets the same game; only `you` differs.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub seq: u64,
    pub capacity: usize,
    pub you: Player,
    pub roster: Vec<SeatInfo>,
    pub stage: Stage,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Lobby,
    Playing {
        game: Box<Game>,
        /// What the most recent change did, for animation and the status line.
        events: Vec<Event>,
    },
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SeatInfo {
    pub seat: Player,
    pub name: String,
    pub occupant: Occupant,
    pub connected: bool,
    pub autoplay: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Occupant {
    Host,
    Guest,
    Ai,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameError {
    Empty,
    TooLarge { len: usize },
    VersionMismatch { theirs: u8 },
    Malformed,
}

pub fn encode<T: Serialize>(message: &T) -> Result<Vec<u8>, FrameError> {
    let mut frame = vec![PROTOCOL_VERSION];
    frame.extend(postcard::to_allocvec(message).map_err(|_| FrameError::Malformed)?);
    if frame.len() > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge { len: frame.len() });
    }
    Ok(frame)
}

pub fn decode<T: for<'de> Deserialize<'de>>(frame: &[u8]) -> Result<T, FrameError> {
    let (&version, body) = frame.split_first().ok_or(FrameError::Empty)?;
    if frame.len() > MAX_FRAME_LEN {
        return Err(FrameError::TooLarge { len: frame.len() });
    }
    if version != PROTOCOL_VERSION {
        return Err(FrameError::VersionMismatch { theirs: version });
    }
    postcard::from_bytes(body).map_err(|_| FrameError::Malformed)
}

/// The trimmed name when it has 1 to 20 characters.
pub fn valid_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    let len = trimmed.chars().count();
    (1..=MAX_NAME_LEN)
        .contains(&len)
        .then(|| trimmed.to_string())
}
