//! Regions: groups of squares connected through open edges, and who occupies them.

use serde::{Deserialize, Serialize};

use crate::board::{Dir, Pos, SIZE, Walls};
use crate::game::Player;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub squares: Vec<Pos>,
    /// Players with at least one piece inside, in seat order.
    pub owners: Vec<Player>,
}

impl Region {
    /// The one player who has this region to themselves, if any.
    pub fn sole_owner(&self) -> Option<Player> {
        match self.owners.as_slice() {
            [owner] => Some(*owner),
            _ => None,
        }
    }
}

/// Flood-fills the board into regions; `pieces[i]` are player i's pieces.
pub fn regions(walls: &Walls, pieces: &[Vec<Pos>]) -> Vec<Region> {
    const CELLS: usize = (SIZE as usize) * (SIZE as usize);
    let mut seen = [false; CELLS];
    // Bit i set on a square where player i has a piece.
    let mut occupants = [0_u8; CELLS];
    for (player, mine) in pieces.iter().enumerate() {
        for pos in mine {
            occupants[pos.index()] |= 1 << player;
        }
    }
    let mut out = Vec::new();
    for start in Pos::all() {
        if seen[start.index()] {
            continue;
        }
        seen[start.index()] = true;
        let mut squares = vec![start];
        let mut next = 0;
        while let Some(&pos) = squares.get(next) {
            next += 1;
            for dir in Dir::ALL {
                if let Some(to) = pos.step(dir).filter(|_| walls.is_open(pos, dir))
                    && !seen[to.index()]
                {
                    seen[to.index()] = true;
                    squares.push(to);
                }
            }
        }
        let present = squares
            .iter()
            .fold(0_u8, |bits, pos| bits | occupants[pos.index()]);
        let owners = (0..pieces.len())
            .filter(|i| present & (1 << i) != 0)
            .map(|i| Player(u8::try_from(i).unwrap_or(u8::MAX)))
            .collect();
        out.push(Region { squares, owners });
    }
    out
}
