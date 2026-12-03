//! Game state: placement, turns and their validation.

use serde::{Deserialize, Serialize};

use crate::board::{Dir, Pos, Walls};
use crate::regions::{Region, regions};
use crate::rules::{BREAKER_MIN_PLAYERS, PIECES_PER_PLAYER, Shape, shape, wall_supply};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Player(pub u8);

impl Player {
    pub fn index(self) -> usize {
        usize::from(self.0)
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Puts the next piece on an empty square (placement phase).
    Place(Pos),
    /// Moves `piece` 0-2 steps to `to`, then builds `wall` on one of `to`'s open sides.
    Turn {
        piece: u8,
        to: Pos,
        wall: Option<Dir>,
    },
    /// Spends the player's one wall breaker (games of three or more): `piece` steps
    /// across the wall beside it onto the empty square `to`, destroying that wall, then
    /// builds `wall` as in a normal turn.
    Break {
        piece: u8,
        to: Pos,
        wall: Option<Dir>,
    },
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Placing,
    Playing,
    Over,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rejection {
    NotYourTurn,
    WrongPhase,
    OffBoard,
    MustMove,
    Occupied,
    NoSuchPiece,
    Unreachable,
    WallRequired,
    WallNotAllowed,
    WallTaken,
    NoBreaker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupError {
    UnsupportedPlayers,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Placed {
        player: Player,
        pos: Pos,
    },
    Moved {
        player: Player,
        piece: u8,
        from: Pos,
        to: Pos,
    },
    Walled {
        player: Player,
        pos: Pos,
        dir: Dir,
    },
    Ended(Outcome),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndReason {
    /// Every region holds pieces of at most one player.
    Separated,
    /// Nobody who shares a region has walls left, so no score can change.
    OutOfWalls,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// Squares each player has to themselves, by seat.
    pub scores: Vec<u32>,
    /// Each player's largest region they have to themselves, the tie-break.
    pub largest: Vec<u32>,
    /// Highest score, then largest region; more than one when still tied.
    pub winners: Vec<Player>,
    pub reason: EndReason,
}

/// The most recent turn, kept so every player can see what just happened.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct LastTurn {
    pub player: Player,
    pub piece: u8,
    pub from: Pos,
    pub to: Pos,
    pub wall: Option<Dir>,
    /// Squares each player gained this turn, by seat.
    pub claimed: Vec<u32>,
    /// True when the piece broke through a wall to get there.
    #[serde(default)]
    pub broke: bool,
}

impl LastTurn {
    /// The squares the piece left and crossed on its way, not counting where it stopped.
    pub fn path(&self) -> Vec<Pos> {
        let toward = |a: u8, b: u8| i16::from(b.cmp(&a) as i8);
        let (dr, dc) = (
            toward(self.from.row, self.to.row),
            toward(self.from.col, self.to.col),
        );
        let mut path = Vec::new();
        let mut at = self.from;
        while at != self.to {
            path.push(at);
            let next = (i16::from(at.row) + dr, i16::from(at.col) + dc);
            match (u8::try_from(next.0), u8::try_from(next.1)) {
                (Ok(row), Ok(col)) => at = Pos { row, col },
                _ => break,
            }
        }
        path
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Game {
    walls: Walls,
    pieces: Vec<Vec<Pos>>,
    walls_left: Vec<u8>,
    phase: Phase,
    /// Placements made so far, which indexes the snake order.
    placed: usize,
    /// Whose turn it is while playing.
    turn: Player,
    outcome: Option<Outcome>,
    /// Who built each wall, by edge id, so walls can show their builder's colour.
    #[serde(default)]
    builders: Vec<(u8, Player)>,
    #[serde(default)]
    last: Option<LastTurn>,
    /// Whether each player still has their wall breaker; empty in games without them.
    #[serde(default)]
    breakers: Vec<bool>,
}

impl Game {
    pub fn new(players: usize) -> Result<Game, SetupError> {
        let supply = wall_supply(players).ok_or(SetupError::UnsupportedPlayers)?;
        Ok(Game {
            walls: Walls::default(),
            pieces: vec![Vec::new(); players],
            walls_left: vec![supply; players],
            phase: Phase::Placing,
            placed: 0,
            turn: Player(0),
            outcome: None,
            builders: Vec::new(),
            last: None,
            breakers: vec![players >= BREAKER_MIN_PLAYERS; players],
        })
    }

    pub fn players(&self) -> usize {
        self.pieces.len()
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn walls(&self) -> &Walls {
        &self.walls
    }

    pub fn walls_left(&self, player: Player) -> u8 {
        self.walls_left.get(player.index()).copied().unwrap_or(0)
    }

    pub fn pieces(&self, player: Player) -> &[Pos] {
        self.pieces.get(player.index()).map_or(&[], Vec::as_slice)
    }

    pub fn piece_at(&self, pos: Pos) -> Option<(Player, u8)> {
        self.pieces.iter().enumerate().find_map(|(player, pieces)| {
            let piece = pieces.iter().position(|&p| p == pos)?;
            Some((player_at(player), piece_id(piece)))
        })
    }

    /// Who acts next; None once the game is over.
    pub fn actor(&self) -> Option<Player> {
        match self.phase {
            Phase::Placing => Some(self.placer(self.placed)),
            Phase::Playing => Some(self.turn),
            Phase::Over => None,
        }
    }

    /// Squares `piece` can end on: 0, 1 or 2 orthogonal steps through open edges and
    /// empty squares, its own square included.
    /// Where a piece may end its move: 1 or 2 steps away. A player none of whose pieces
    /// can move stays put instead, so nobody ever has to pass.
    pub fn destinations(&self, player: Player, piece: u8) -> Vec<Pos> {
        let Some(&start) = self.pieces(player).get(usize::from(piece)) else {
            return Vec::new();
        };
        if !self.can_move(player) {
            return vec![start];
        }
        self.reach(start, piece)
    }

    /// Who built the wall on this edge; None for an open edge, the border, or a wall that
    /// predates builders being recorded.
    pub fn wall_owner(&self, pos: Pos, dir: Dir) -> Option<Player> {
        let id = Walls::edge_id(pos, dir)?;
        self.builders
            .iter()
            .find(|&&(edge, _)| edge == id)
            .map(|&(_, player)| player)
    }

    pub fn has_breaker(&self, player: Player) -> bool {
        self.breakers.get(player.index()).copied().unwrap_or(false)
    }

    /// Empty squares `piece` could reach by breaking the wall beside it; none once its
    /// player's breaker is spent.
    pub fn break_targets(&self, player: Player, piece: u8) -> Vec<Pos> {
        let Some(&start) = self.pieces(player).get(usize::from(piece)) else {
            return Vec::new();
        };
        if !self.has_breaker(player) {
            return Vec::new();
        }
        Dir::ALL
            .into_iter()
            .filter(|&dir| !self.walls.is_open(start, dir))
            .filter_map(|dir| start.step(dir))
            .filter(|&to| self.piece_at(to).is_none())
            .collect()
    }

    /// This game with `player`'s breaker spent on the wall between `piece` and `to`, before
    /// the piece moves; an error when that is not a legal break.
    fn broken(&self, player: Player, piece: u8, to: Pos) -> Result<Game, Rejection> {
        if !self.has_breaker(player) {
            return Err(Rejection::NoBreaker);
        }
        if !self.break_targets(player, piece).contains(&to) {
            return Err(Rejection::Unreachable);
        }
        let from = self.pieces(player)[usize::from(piece)];
        let dir = Dir::ALL
            .into_iter()
            .find(|&dir| from.step(dir) == Some(to))
            .ok_or(Rejection::Unreachable)?;
        let mut next = self.clone();
        next.walls.remove(from, dir);
        let id = Walls::edge_id(from, dir);
        next.builders.retain(|&(edge, _)| Some(edge) != id);
        next.breakers[player.index()] = false;
        Ok(next)
    }

    /// True when it is play and none of `player`'s pieces can move, so their turn can
    /// only stay put (and wall, if they can).
    pub fn is_stuck(&self, player: Player) -> bool {
        self.phase == Phase::Playing && !self.can_move(player)
    }

    /// True when `player`'s turn would be a bare pass: nothing can move, there is no wall
    /// they could build, and no wall to break through. Such a turn is skipped.
    fn only_passes(&self, player: Player) -> bool {
        !self.can_move(player) && !self.can_wall(player) && self.break_actions(player).is_empty()
    }

    /// The seat after `player` that has a real turn to take; `player`'s neighbour when
    /// everyone would only pass, which the end of the game rules out.
    fn next_with_a_turn(&self, player: Player) -> Player {
        let mut seat = self.next_seat(player);
        for _ in 0..self.players() {
            if !self.only_passes(seat) {
                return seat;
            }
            seat = self.next_seat(seat);
        }
        self.next_seat(player)
    }

    fn can_move(&self, player: Player) -> bool {
        self.pieces(player)
            .iter()
            .enumerate()
            .any(|(i, &pos)| !self.reach(pos, piece_id(i)).is_empty())
    }

    /// Empty squares `piece` can step to from `start`. Walls, pieces and the border block.
    /// A diagonal needs one of the two routes around its corner clear: no wall on either
    /// side of the corner square and no piece on it. So a circle never leaves its region,
    /// and one with every side blocked cannot slip out between two blocks.
    fn reach(&self, start: Pos, piece: u8) -> Vec<Pos> {
        let open = |from: Pos, dir: Dir| self.walls.is_open(from, dir);
        let empty = |pos: Pos| self.piece_at(pos).is_none();
        let mut reach = Vec::new();
        for dir in Dir::ALL {
            let Some(one) = start.step(dir).filter(|&to| open(start, dir) && empty(to)) else {
                continue;
            };
            reach.push(one);
            if shape(piece) == Shape::Square
                && let Some(two) = one.step(dir).filter(|&to| open(one, dir) && empty(to))
            {
                reach.push(two);
            }
        }
        if shape(piece) == Shape::Circle {
            for (a, b) in [
                (Dir::North, Dir::East),
                (Dir::North, Dir::West),
                (Dir::South, Dir::East),
                (Dir::South, Dir::West),
            ] {
                let Some(to) = start.step(a).and_then(|p| p.step(b)) else {
                    continue;
                };
                let via = |first: Dir, second: Dir| {
                    open(start, first)
                        && start
                            .step(first)
                            .is_some_and(|mid| empty(mid) && open(mid, second))
                };
                if empty(to) && (via(a, b) || via(b, a)) {
                    reach.push(to);
                }
            }
        }
        reach
    }

    /// Every action `player` may take now; empty when it is not their turn.
    pub fn legal_actions(&self, player: Player) -> Vec<Action> {
        if self.actor() != Some(player) {
            return Vec::new();
        }
        match self.phase {
            Phase::Placing => Pos::all()
                .filter(|&pos| self.piece_at(pos).is_none())
                .map(Action::Place)
                .collect(),
            Phase::Playing => (0..self.pieces(player).len())
                .map(piece_id)
                .flat_map(|piece| {
                    self.destinations(player, piece)
                        .into_iter()
                        .flat_map(move |to| {
                            self.wall_options(player, to)
                                .into_iter()
                                .map(move |wall| Action::Turn { piece, to, wall })
                        })
                })
                .chain(self.break_actions(player))
                .collect(),
            Phase::Over => Vec::new(),
        }
    }

    fn break_actions(&self, player: Player) -> Vec<Action> {
        let mut actions = Vec::new();
        for piece in (0..self.pieces(player).len()).map(piece_id) {
            for to in self.break_targets(player, piece) {
                if let Ok(next) = self.broken(player, piece, to) {
                    actions.extend(
                        next.wall_options(player, to)
                            .into_iter()
                            .map(|wall| Action::Break { piece, to, wall }),
                    );
                }
            }
        }
        actions
    }

    pub fn apply(&mut self, player: Player, action: Action) -> Result<Vec<Event>, Rejection> {
        if self.actor() != Some(player) {
            return Err(if self.phase == Phase::Over {
                Rejection::WrongPhase
            } else {
                Rejection::NotYourTurn
            });
        }
        match (self.phase, action) {
            (Phase::Placing, Action::Place(pos)) => self.place(player, pos),
            (Phase::Playing, Action::Turn { piece, to, wall }) => {
                self.take_turn(player, piece, to, wall)
            }
            (Phase::Playing, Action::Break { piece, to, wall }) => {
                let mut next = self.broken(player, piece, to)?;
                let events = next.finish_turn(player, piece, to, wall, true)?;
                *self = next;
                Ok(events)
            }
            _ => Err(Rejection::WrongPhase),
        }
    }

    pub fn last_turn(&self) -> Option<&LastTurn> {
        self.last.as_ref()
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    pub fn regions(&self) -> Vec<Region> {
        regions(&self.walls, &self.pieces)
    }

    /// Squares each player has to themselves right now; shared and empty regions count
    /// for nobody, and nothing counts until every piece is on the board.
    pub fn scores(&self) -> Vec<u32> {
        if self.phase == Phase::Placing {
            return vec![0; self.players()];
        }
        self.tally().0
    }

    /// Test and tooling hook: builds a wall without a turn.
    #[doc(hidden)]
    pub fn with_wall(mut self, pos: Pos, dir: Dir) -> Game {
        self.walls.place(pos, dir);
        self
    }

    /// Test and tooling hook: sets a player's remaining walls.
    #[doc(hidden)]
    pub fn with_walls_left(mut self, player: Player, walls: u8) -> Game {
        if let Some(left) = self.walls_left.get_mut(player.index()) {
            *left = walls;
        }
        self
    }

    /// The wall choices a turn ending on `to` allows: one per open side; only `None` when
    /// the player has no walls left; and nothing at all for a walled-in square while the
    /// player could place a wall elsewhere, so a boxed piece cannot be used to pass.
    fn wall_options(&self, player: Player, to: Pos) -> Vec<Option<Dir>> {
        if self.walls_left(player) == 0 {
            return vec![None];
        }
        let sides = self.walls.open_sides(to);
        if sides.is_empty() {
            return if self.can_wall(player) {
                Vec::new()
            } else {
                vec![None]
            };
        }
        sides.into_iter().map(Some).collect()
    }

    /// True when `player` has walls and a piece that is not walled in on all four sides
    /// (every square such a piece can end on has an open side).
    fn can_wall(&self, player: Player) -> bool {
        self.walls_left(player) > 0
            && self
                .pieces(player)
                .iter()
                .any(|&pos| !self.walls.open_sides(pos).is_empty())
    }

    /// The player who makes placement number `n`: seats in order, then back again.
    fn placer(&self, n: usize) -> Player {
        let players = self.players();
        let lap = n % (2 * players);
        player_at(if lap < players {
            lap
        } else {
            2 * players - 1 - lap
        })
    }

    fn place(&mut self, player: Player, pos: Pos) -> Result<Vec<Event>, Rejection> {
        if Pos::new(pos.row, pos.col).is_none() {
            return Err(Rejection::OffBoard);
        }
        if self.piece_at(pos).is_some() {
            return Err(Rejection::Occupied);
        }
        self.pieces[player.index()].push(pos);
        self.placed += 1;
        if self.placed == self.players() * PIECES_PER_PLAYER {
            self.phase = Phase::Playing;
            self.turn = self.next_seat(player);
        }
        Ok(vec![Event::Placed { player, pos }])
    }

    fn take_turn(
        &mut self,
        player: Player,
        piece: u8,
        to: Pos,
        wall: Option<Dir>,
    ) -> Result<Vec<Event>, Rejection> {
        let from = *self
            .pieces(player)
            .get(usize::from(piece))
            .ok_or(Rejection::NoSuchPiece)?;
        let destinations = self.destinations(player, piece);
        if !destinations.contains(&to) {
            return Err(if to == from {
                Rejection::MustMove
            } else {
                Rejection::Unreachable
            });
        }
        self.finish_turn(player, piece, to, wall, false)
    }

    /// Moves `piece` to `to` and builds `wall`, once the move itself has been checked;
    /// changes nothing when the wall is not allowed.
    fn finish_turn(
        &mut self,
        player: Player,
        piece: u8,
        to: Pos,
        wall: Option<Dir>,
        broke: bool,
    ) -> Result<Vec<Event>, Rejection> {
        let from = self.pieces(player)[usize::from(piece)];
        let options = self.wall_options(player, to);
        if !options.contains(&wall) {
            return Err(match wall {
                None => Rejection::WallRequired,
                Some(_) if options == [None] => Rejection::WallNotAllowed,
                Some(_) => Rejection::WallTaken,
            });
        }
        let before = self.tally().0;
        self.pieces[player.index()][usize::from(piece)] = to;
        let mut events = vec![Event::Moved {
            player,
            piece,
            from,
            to,
        }];
        if let Some(dir) = wall {
            self.walls.place(to, dir);
            if let Some(id) = Walls::edge_id(to, dir) {
                self.builders.push((id, player));
            }
            self.walls_left[player.index()] -= 1;
            events.push(Event::Walled {
                player,
                pos: to,
                dir,
            });
        }
        let claimed = self
            .tally()
            .0
            .iter()
            .zip(&before)
            .map(|(after, before)| after.saturating_sub(*before))
            .collect();
        self.last = Some(LastTurn {
            player,
            piece,
            from,
            to,
            wall,
            claimed,
            broke,
        });
        if let Some(outcome) = self.finished() {
            self.turn = self.next_seat(player);
            self.phase = Phase::Over;
            self.outcome = Some(outcome.clone());
            events.push(Event::Ended(outcome));
        } else {
            self.turn = self.next_with_a_turn(player);
        }
        Ok(events)
    }

    /// Scores and largest owned region per player.
    fn tally(&self) -> (Vec<u32>, Vec<u32>) {
        let mut scores = vec![0; self.players()];
        let mut largest = vec![0; self.players()];
        for region in self.regions() {
            if let Some(owner) = region.sole_owner() {
                let size = u32::try_from(region.squares.len()).unwrap_or(u32::MAX);
                scores[owner.index()] += size;
                largest[owner.index()] = largest[owner.index()].max(size);
            }
        }
        (scores, largest)
    }

    /// The outcome when the game has just ended.
    fn finished(&self) -> Option<Outcome> {
        // Only a player with a piece inside a region can wall it, so once nobody sharing a
        // region has walls left, no score can change.
        let regions = self.regions();
        let mut shared = regions.iter().filter(|r| r.owners.len() > 1).peekable();
        let reason = if shared.peek().is_none() {
            EndReason::Separated
        } else if shared.all(|r| r.owners.iter().all(|&o| self.walls_left(o) == 0)) {
            EndReason::OutOfWalls
        } else {
            return None;
        };
        let (scores, largest) = self.tally();
        let best = (0..self.players())
            .map(|i| (scores[i], largest[i]))
            .max()
            .unwrap_or_default();
        let winners = (0..self.players())
            .filter(|&i| (scores[i], largest[i]) == best)
            .map(player_at)
            .collect();
        Some(Outcome {
            scores,
            largest,
            winners,
            reason,
        })
    }

    fn next_seat(&self, player: Player) -> Player {
        player_at((player.index() + 1) % self.players())
    }
}

fn player_at(index: usize) -> Player {
    Player(u8::try_from(index).expect("at most four players"))
}

fn piece_id(index: usize) -> u8 {
    u8::try_from(index).expect("two pieces per player")
}
