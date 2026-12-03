//! The step-by-step rules: each lesson is a few frames of a small board, built by playing
//! real moves on a real game, so a picture can never show something the rules forbid.

use fenceline_core::board::{Dir, Pos};
use fenceline_core::game::{Action, Game, Player};

/// The player the lessons call "you".
pub const YOU: Player = Player(1);

/// One picture in a lesson: the board, and what to mark on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub game: Game,
    /// Squares the piece being shown could move to.
    pub dots: Vec<Pos>,
    /// Walls that could be built now, drawn faintly.
    pub options: Vec<(Pos, Dir)>,
    /// Squares a piece could break through to.
    pub bolts: Vec<Pos>,
    /// Whether to show each player's squares under the board.
    pub scores: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lesson {
    pub title: &'static str,
    pub body: &'static str,
    /// How long each frame shows.
    pub beat_ms: u64,
    pub frames: Vec<Frame>,
}

pub fn lessons() -> Vec<Lesson> {
    vec![
        goal(),
        placing(),
        circle(),
        square(),
        walling(),
        blocking(),
        claiming(),
        ending(),
        breaking(),
    ]
}

fn pos(row: u8, col: u8) -> Pos {
    Pos { row, col }
}

/// A game of `players` with pieces put down at `squares`, in placement order: each seat's
/// circle first, back and forth, as the rules deal them out.
fn table(players: usize, squares: &[(u8, u8)]) -> Game {
    let mut game = Game::new(players).expect("a lesson's table size is supported");
    for &(row, col) in squares {
        let player = game.actor().expect("placing is still going on");
        game.apply(player, Action::Place(pos(row, col)))
            .expect("a lesson places on an empty square");
    }
    game
}

/// `game` after `player` takes `action`, which must be legal.
fn after(mut game: Game, player: Player, action: Action) -> Game {
    game.apply(player, action)
        .expect("a lesson's move is legal");
    game
}

fn walled(game: Game, walls: &[(u8, u8, Dir)]) -> Game {
    walls
        .iter()
        .fold(game, |g, &(row, col, dir)| g.with_wall(pos(row, col), dir))
}

fn still(game: Game) -> Frame {
    Frame {
        game,
        dots: Vec::new(),
        options: Vec::new(),
        bolts: Vec::new(),
        scores: false,
    }
}

/// The board with the squares `piece` of yours could move to marked.
fn moves(game: Game, piece: u8) -> Frame {
    let start = game.pieces(YOU).get(usize::from(piece)).copied();
    let dots = game
        .destinations(YOU, piece)
        .into_iter()
        .filter(|&to| Some(to) != start)
        .collect();
    Frame {
        dots,
        ..still(game)
    }
}

fn scored(game: Game) -> Frame {
    Frame {
        scores: true,
        ..still(game)
    }
}

/// Two players' pieces, yours in the middle where they have room to show their moves.
const OPEN: [(u8, u8); 4] = [(6, 0), (3, 3), (6, 6), (0, 0)];

fn goal() -> Lesson {
    let base = table(2, &[(2, 5), (1, 1), (5, 2), (4, 6)]);
    let frames = (0..=7)
        .map(|built| {
            let fence: Vec<_> = (0..built).map(|row| (row, 4, Dir::West)).collect();
            let game = walled(base.clone(), &fence);
            if built == 7 {
                scored(game)
            } else {
                still(game)
            }
        })
        .collect();
    Lesson {
        title: "Fence off the most squares",
        body: "Players take turns moving a piece and building a wall on a 7 by 7 board. \
               Wall off parts of the board for yourself: whoever has the most squares \
               fenced in at the end wins.",
        beat_ms: 600,
        frames,
    }
}

fn placing() -> Lesson {
    let squares = [(1, 1), (5, 5), (1, 5), (5, 1)];
    Lesson {
        title: "Place your pieces",
        body: "Everyone has two pieces. Before play starts you take turns putting them on \
               empty squares, in seat order and then back again. Your first piece is a \
               circle, your second a square.",
        beat_ms: 900,
        frames: (0..=squares.len())
            .map(|n| still(table(2, &squares[..n])))
            .collect(),
    }
}

fn circle() -> Lesson {
    let moved = table(2, &[(6, 0), (2, 4), (6, 6), (0, 0)]);
    Lesson {
        title: "The circle steps one square",
        body: "Your circle moves one square in any of the eight directions, diagonals \
               included.",
        beat_ms: 1300,
        frames: vec![
            moves(table(2, &OPEN), 0),
            still(moved.clone()),
            moves(moved, 0),
        ],
    }
}

fn square() -> Lesson {
    let wall = [(3, 4, Dir::West)];
    let start = walled(table(2, &[(1, 3), (6, 6), (3, 3), (0, 0)]), &wall);
    let moved = walled(table(2, &[(1, 3), (6, 6), (3, 1), (0, 0)]), &wall);
    Lesson {
        title: "The square slides one or two",
        body: "Your square moves one or two squares in a straight line, never \
               diagonally. It can't pass a wall, another piece or the edge of the board.",
        beat_ms: 1300,
        frames: vec![moves(start, 1), still(moved.clone()), moves(moved, 1)],
    }
}

fn walling() -> Lesson {
    let start = table(2, &OPEN);
    let stopped = pos(3, 4);
    let arrived = table(2, &[(6, 0), (3, 4), (6, 6), (0, 0)]);
    let options = arrived
        .walls()
        .open_sides(stopped)
        .into_iter()
        .map(|dir| (stopped, dir))
        .collect();
    let built = after(
        start.clone(),
        YOU,
        Action::Turn {
            piece: 0,
            to: stopped,
            wall: Some(Dir::East),
        },
    );
    Lesson {
        title: "Then build a wall",
        body: "Every move ends with a wall on one side of the square your piece stopped \
               on. While you have walls left you must build one: 28 each with two \
               players, 22 with three, 18 with four.",
        beat_ms: 1300,
        frames: vec![
            moves(start, 0),
            Frame {
                options,
                ..still(arrived)
            },
            still(built),
        ],
    }
}

fn blocking() -> Lesson {
    let base = table(2, &[(3, 4), (3, 3), (6, 6), (0, 0)]);
    let two = walled(base, &[(3, 3, Dir::North), (3, 3, Dir::West)]);
    let three = walled(two.clone(), &[(3, 3, Dir::South)]);
    Lesson {
        title: "Walls and pieces block",
        body: "Nothing moves through a wall, another piece or the edge of the board. A \
               diagonal step needs a clear way round the corner: one of the two squares \
               beside it empty, with no wall in the way. Here the circle ends up boxed in.",
        beat_ms: 1600,
        frames: vec![moves(two, 0), moves(three, 0)],
    }
}

fn claiming() -> Lesson {
    let start = walled(
        table(2, &[(1, 1), (5, 4), (1, 5), (2, 3)]),
        &[(5, 5, Dir::North), (5, 6, Dir::North), (6, 5, Dir::West)],
    );
    let closed = after(
        start.clone(),
        YOU,
        Action::Turn {
            piece: 0,
            to: pos(5, 5),
            wall: Some(Dir::West),
        },
    );
    Lesson {
        title: "Claim a region",
        body: "Close off a region that holds only your pieces and its squares are yours. \
               A region where more than one player has a piece counts for nobody, so wall \
               yourself apart before the walls run out.",
        beat_ms: 1500,
        frames: vec![moves(start, 0), scored(closed)],
    }
}

fn ending() -> Lesson {
    let base = table(2, &[(1, 1), (5, 2), (4, 5), (0, 5)]);
    let fence = |cols: u8| -> Vec<_> { (0..cols).map(|col| (3, col, Dir::North)).collect() };
    Lesson {
        title: "The game ends",
        body: "The game ends when every region holds only one player's pieces, or when \
               nobody who shares a region has walls left. Most squares wins; on a tie, \
               the bigger single region wins.",
        beat_ms: 1500,
        frames: vec![
            still(walled(base.clone(), &fence(6))),
            scored(walled(base, &fence(7))),
        ],
    }
}

fn breaking() -> Lesson {
    let start = walled(
        table(3, &[(0, 0), (3, 3), (6, 0), (6, 6), (0, 6), (1, 1)]),
        &[(3, 3, Dir::East)],
    );
    let bolts = start.break_targets(YOU, 0);
    let broken = after(
        start.clone(),
        YOU,
        Action::Break {
            piece: 0,
            to: pos(3, 4),
            wall: Some(Dir::North),
        },
    );
    Lesson {
        title: "Break through, once",
        body: "With three or four players, each player may once per game move a piece \
               straight across a wall, breaking it. A new wall follows as usual.",
        beat_ms: 1500,
        frames: vec![
            Frame {
                bolts,
                ..still(start)
            },
            still(broken),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesson(title: &str) -> Lesson {
        lessons()
            .into_iter()
            .find(|l| l.title == title)
            .unwrap_or_else(|| panic!("no lesson {title}"))
    }

    fn sorted(mut v: Vec<Pos>) -> Vec<Pos> {
        v.sort();
        v
    }

    #[test]
    fn every_lesson_has_words_and_pictures() {
        let all = lessons();
        assert_eq!(all.len(), 9);
        for l in &all {
            assert!(!l.title.is_empty() && !l.body.is_empty());
            assert!(!l.frames.is_empty(), "{}", l.title);
            assert!(l.beat_ms >= 500, "{}", l.title);
        }
    }

    #[test]
    fn the_circle_lesson_marks_all_eight_neighbours() {
        let first = &lesson("The circle steps one square").frames[0];
        let around: Vec<Pos> = (2..=4)
            .flat_map(|r| (2..=4).map(move |c| pos(r, c)))
            .filter(|&p| p != pos(3, 3))
            .collect();
        assert_eq!(sorted(first.dots.clone()), sorted(around));
    }

    #[test]
    fn the_square_lesson_stops_at_walls_and_pieces() {
        let first = &lesson("The square slides one or two").frames[0];
        assert_eq!(
            sorted(first.dots.clone()),
            sorted(vec![pos(2, 3), pos(3, 2), pos(3, 1), pos(4, 3), pos(5, 3)])
        );
    }

    #[test]
    fn the_wall_lesson_offers_every_open_side_then_builds_yours() {
        let frames = &lesson("Then build a wall").frames;
        assert_eq!(frames[1].options.len(), 4);
        let last = &frames.last().unwrap().game;
        assert_eq!(last.wall_owner(pos(3, 4), Dir::East), Some(YOU));
    }

    #[test]
    fn the_blocking_lesson_ends_with_the_circle_boxed_in() {
        let frames = &lesson("Walls and pieces block").frames;
        assert_eq!(
            sorted(frames[0].dots.clone()),
            sorted(vec![pos(4, 2), pos(4, 3), pos(4, 4)])
        );
        assert!(frames.last().unwrap().dots.is_empty());
    }

    #[test]
    fn the_claim_lesson_fences_four_squares_for_you() {
        let frames = &lesson("Claim a region").frames;
        assert_eq!(frames[0].game.scores()[YOU.index()], 0);
        let last = frames.last().unwrap();
        assert_eq!(last.game.scores()[YOU.index()], 4);
        assert!(last.scores);
    }

    #[test]
    fn the_first_lesson_ends_with_you_ahead() {
        let last = lesson("Fence off the most squares")
            .frames
            .last()
            .unwrap()
            .clone();
        assert!(last.scores);
        assert_eq!(last.game.scores(), vec![21, 28]);
    }

    #[test]
    fn the_ending_lesson_splits_the_board_in_your_favour() {
        let last = lesson("The game ends").frames.last().unwrap().clone();
        assert_eq!(last.game.scores(), vec![21, 28]);
    }

    #[test]
    fn the_breaker_lesson_breaks_the_wall_it_marks() {
        let frames = &lesson("Break through, once").frames;
        assert_eq!(frames[0].bolts, vec![pos(3, 4)]);
        let last = &frames.last().unwrap().game;
        assert!(last.walls().is_open(pos(3, 3), Dir::East));
        assert_eq!(last.pieces(YOU)[0], pos(3, 4));
        assert!(!last.has_breaker(YOU));
    }

    #[test]
    fn placing_shows_each_piece_arriving_in_snake_order() {
        let frames = &lesson("Place your pieces").frames;
        let placed: Vec<usize> = frames
            .iter()
            .map(|f| (0..2).map(|p| f.game.pieces(Player(p)).len()).sum())
            .collect();
        assert_eq!(placed, vec![0, 1, 2, 3, 4]);
        assert_eq!(frames[2].game.pieces(YOU).len(), 1);
        assert_eq!(frames[3].game.pieces(YOU).len(), 2);
    }
}
