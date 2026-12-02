//! The game's tunable numbers. Change them here after playtesting.

/// Pieces each player places before play.
pub const PIECES_PER_PLAYER: usize = 2;

/// Fewest and most players at one table.
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 4;

/// Walls each player starts with, by table size.
/// Games with at least this many players give each player one wall breaker.
pub const BREAKER_MIN_PLAYERS: usize = 3;

pub fn wall_supply(players: usize) -> Option<u8> {
    match players {
        2 => Some(28),
        3 => Some(22),
        4 => Some(18),
        _ => None,
    }
}

/// How a piece moves. Each player's first piece placed is a circle, the second a square.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// One step in any of the eight directions.
    Circle,
    /// One or two steps in a straight line.
    Square,
}

pub fn shape(piece: u8) -> Shape {
    if piece == 0 {
        Shape::Circle
    } else {
        Shape::Square
    }
}
