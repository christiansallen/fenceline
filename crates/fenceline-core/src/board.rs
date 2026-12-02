//! The 7×7 grid, positions, directions and walls on the edges between squares.

use serde::{Deserialize, Serialize};

/// Squares along each side of the board.
pub const SIZE: u8 = 7;

/// Positions arrive from guests, saves and snapshots; decoding refuses any off the board so
/// an index past the grid never reaches the rules.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(try_from = "(u8, u8)", into = "(u8, u8)")]
pub struct Pos {
    pub row: u8,
    pub col: u8,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dir {
    North,
    East,
    South,
    West,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OffBoard;

impl std::fmt::Display for OffBoard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("position off the board")
    }
}

impl TryFrom<(u8, u8)> for Pos {
    type Error = OffBoard;

    fn try_from((row, col): (u8, u8)) -> Result<Pos, OffBoard> {
        Pos::new(row, col).ok_or(OffBoard)
    }
}

impl From<Pos> for (u8, u8) {
    fn from(pos: Pos) -> (u8, u8) {
        (pos.row, pos.col)
    }
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::North, Dir::East, Dir::South, Dir::West];
}

impl Pos {
    pub fn new(row: u8, col: u8) -> Option<Pos> {
        (row < SIZE && col < SIZE).then_some(Pos { row, col })
    }

    pub fn step(self, dir: Dir) -> Option<Pos> {
        let (row, col) = match dir {
            Dir::North => (self.row.checked_sub(1)?, self.col),
            Dir::South => (self.row + 1, self.col),
            Dir::West => (self.row, self.col.checked_sub(1)?),
            Dir::East => (self.row, self.col + 1),
        };
        Pos::new(row, col)
    }

    pub fn all() -> impl Iterator<Item = Pos> {
        (0..SIZE).flat_map(|row| (0..SIZE).map(move |col| Pos { row, col }))
    }

    pub fn index(self) -> usize {
        usize::from(self.row) * usize::from(SIZE) + usize::from(self.col)
    }
}

/// Every wall on the board. Each edge between two squares is one bit, so a wall seen from
/// either side is the same wall; the outer border is always closed and never stored.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Walls {
    /// Bit `row * SIZE + col`: the edge below square (row, col), for rows 0..SIZE-1.
    below: u64,
    /// Bit `row * (SIZE - 1) + col`: the edge right of square (row, col), for cols 0..SIZE-1.
    right: u64,
}

enum Edge {
    Below(u32),
    Right(u32),
}

fn edge(pos: Pos, dir: Dir) -> Option<Edge> {
    let other = pos.step(dir)?;
    let (a, b) = if other < pos {
        (other, pos)
    } else {
        (pos, other)
    };
    let (row, col) = (u32::from(a.row), u32::from(a.col));
    Some(if a.row == b.row {
        Edge::Right(row * u32::from(SIZE - 1) + col)
    } else {
        Edge::Below(row * u32::from(SIZE) + col)
    })
}

impl Walls {
    /// True when nothing blocks crossing from `pos` towards `dir`.
    pub fn is_open(&self, pos: Pos, dir: Dir) -> bool {
        match edge(pos, dir) {
            None => false,
            Some(Edge::Below(bit)) => self.below & (1 << bit) == 0,
            Some(Edge::Right(bit)) => self.right & (1 << bit) == 0,
        }
    }

    /// Builds a wall on an open edge; false when the edge is the border or already walled.
    pub fn place(&mut self, pos: Pos, dir: Dir) -> bool {
        if !self.is_open(pos, dir) {
            return false;
        }
        match edge(pos, dir) {
            Some(Edge::Below(bit)) => self.below |= 1 << bit,
            Some(Edge::Right(bit)) => self.right |= 1 << bit,
            None => return false,
        }
        true
    }

    /// Takes down a wall; false when the edge is the border or already open.
    pub fn remove(&mut self, pos: Pos, dir: Dir) -> bool {
        if self.is_open(pos, dir) {
            return false;
        }
        match edge(pos, dir) {
            Some(Edge::Below(bit)) => self.below &= !(1 << bit),
            Some(Edge::Right(bit)) => self.right &= !(1 << bit),
            None => return false,
        }
        true
    }

    pub fn open_sides(&self, pos: Pos) -> Vec<Dir> {
        Dir::ALL
            .into_iter()
            .filter(|&dir| self.is_open(pos, dir))
            .collect()
    }

    /// One number per inner edge, the same from either side; None on the border.
    pub fn edge_id(pos: Pos, dir: Dir) -> Option<u8> {
        let id = match edge(pos, dir)? {
            Edge::Below(bit) => bit,
            Edge::Right(bit) => u32::from(SIZE) * u32::from(SIZE) + bit,
        };
        u8::try_from(id).ok()
    }

    pub fn count(&self) -> usize {
        (self.below.count_ones() + self.right.count_ones()) as usize
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn p(row: u8, col: u8) -> Pos {
        Pos::new(row, col).expect("on the board")
    }

    #[test]
    fn border_edges_are_closed() {
        let walls = Walls::default();
        assert!(!walls.is_open(p(0, 0), Dir::North));
        assert!(!walls.is_open(p(0, 0), Dir::West));
        assert!(!walls.is_open(p(6, 6), Dir::East));
        assert!(!walls.is_open(p(6, 6), Dir::South));
        assert!(walls.is_open(p(3, 3), Dir::North));
    }

    #[test]
    fn wall_is_shared_by_both_squares() {
        let mut walls = Walls::default();
        assert!(walls.place(p(3, 3), Dir::East));
        assert!(!walls.is_open(p(3, 4), Dir::West));
        assert!(walls.place(p(2, 2), Dir::South));
        assert!(!walls.is_open(p(3, 2), Dir::North));
        assert_eq!(walls.count(), 2);
    }

    #[test]
    fn placing_twice_fails() {
        let mut walls = Walls::default();
        assert!(walls.place(p(3, 3), Dir::East));
        assert!(!walls.place(p(3, 4), Dir::West));
        assert!(!walls.place(p(0, 0), Dir::North));
        assert_eq!(walls.count(), 1);
    }

    #[test]
    fn corner_has_two_open_sides() {
        let walls = Walls::default();
        assert_eq!(walls.open_sides(p(0, 0)), vec![Dir::East, Dir::South]);
        assert_eq!(walls.open_sides(p(3, 3)).len(), 4);
    }

    #[test]
    fn positions_stay_on_the_board() {
        assert!(Pos::new(7, 0).is_none());
        assert_eq!(p(0, 0).step(Dir::North), None);
        assert_eq!(p(0, 0).step(Dir::East), Some(p(0, 1)));
        assert_eq!(Pos::all().count(), 49);
    }
}
