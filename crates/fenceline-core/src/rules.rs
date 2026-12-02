//! The game's tunable numbers. Change them here after playtesting.

/// Pieces each player places before play.
pub const PIECES_PER_PLAYER: usize = 2;

/// Fewest and most players at one table.
pub const MIN_PLAYERS: usize = 2;
pub const MAX_PLAYERS: usize = 4;

/// Walls each player starts with, by table size.
pub fn wall_supply(players: usize) -> Option<u8> {
    match players {
        2 => Some(16),
        3 => Some(12),
        4 => Some(10),
        _ => None,
    }
}
