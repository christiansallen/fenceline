//! Pure UI logic: board sizing, turning taps into actions, and the status line.

use fenceline_core::board::{Dir, Pos, SIZE};
use fenceline_core::game::{Action, EndReason, Game, LastTurn, Phase, Player};
use fenceline_core::rules::{Shape, shape};
use fenceline_net::{Occupant, SeatInfo, Snapshot, Stage};

/// Space around the board.
pub const PAD: f32 = 12.0;
/// Height of the players' bar above the board, with room for a line under a name.
pub const TOP_BAR: f32 = 72.0;
/// Height of the status line and its gap above the board.
pub const STATUS_LINE: f32 = 36.0;
/// Height of the buttons under the board when they do not fit in the top bar.
pub const ACTIONS_ROW: f32 = 52.0;
/// From this width the table's buttons share the top bar with the players.
pub const WIDE_TABLE: f32 = 640.0;
/// The players' bar never grows wider than this, nor narrower than the board.
pub const TABLE_MAX: f32 = 900.0;
/// From this width the home screen sets its title and its actions side by side.
pub const WIDE: f32 = 820.0;
/// How wide the panel of actions is beside the title or the code on a wide screen.
pub const ACTIONS_WIDTH: f32 = 400.0;
/// The home screen's content never grows wider than this.
pub const HOME_MAX: f32 = 1000.0;
/// Roughly how tall the title, fence and line under them stand on a narrow screen.
pub const HERO_HEIGHT: f32 = 240.0;
/// The board never grows past this, even on big screens.
pub const MAX_SIDE: f32 = 960.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub cell: f32,
    /// The grid line between two touching squares.
    pub line: f32,
    /// The frame around the board.
    pub frame: f32,
    /// The table's buttons sit in the top bar beside the players; otherwise under the board.
    pub wide: bool,
}

impl Metrics {
    pub fn side(&self) -> f32 {
        f32::from(SIZE) * self.cell + f32::from(SIZE - 1) * self.line + 2.0 * self.frame
    }

    /// How thick a wall is drawn over the line it stands on.
    pub fn wall(&self) -> f32 {
        (self.cell * 0.11).clamp(5.0, 10.0).round()
    }

    /// How thick the area is that takes a tap on a wall the player may build.
    pub fn wall_target(&self) -> f32 {
        (self.cell * 0.4).max(24.0)
    }
}

/// Height of everything on the table screen but the board: the players' bar, the status
/// line, the buttons when they sit under the board, and the space between.
pub fn table_chrome(wide: bool) -> f32 {
    let actions = if wide { 0.0 } else { ACTIONS_ROW };
    TOP_BAR + STATUS_LINE + actions + 4.0 * PAD
}

/// Sizes the board so it and the rest of the table fit the window without scrolling.
pub fn board_metrics(width: f32, height: f32) -> Metrics {
    let wide = width >= WIDE_TABLE;
    let avail = (width - 2.0 * PAD).min(height - table_chrome(wide));
    let side = avail.clamp(120.0, MAX_SIDE);
    let frame = (side * 0.014).clamp(4.0, 10.0).floor();
    let line = if side >= 480.0 { 2.0 } else { 1.0 };
    let cell = ((side - 2.0 * frame - f32::from(SIZE - 1) * line) / f32::from(SIZE)).floor();
    Metrics {
        cell,
        line,
        frame,
        wide,
    }
}

/// Width of the players' bar: as wide as the window allows up to `TABLE_MAX`, never
/// narrower than the board under it.
pub fn table_width(width: f32, m: Metrics) -> f32 {
    (width - 2.0 * PAD).min(TABLE_MAX).max(m.side())
}

/// Top-left corner of a square within the board, past the frame and the lines before it.
pub fn square_origin(m: Metrics, pos: Pos) -> (f32, f32) {
    let at = |i: u8| m.frame + f32::from(i) * (m.cell + m.line);
    (at(pos.col), at(pos.row))
}

/// The middle of the edge on side `dir` of square `pos`, in the line between the squares.
pub fn edge_center(m: Metrics, pos: Pos, dir: Dir) -> (f32, f32) {
    let (x, y) = square_origin(m, pos);
    let half = m.cell / 2.0;
    let out = m.line / 2.0;
    match dir {
        Dir::North => (x + half, y - out),
        Dir::South => (x + half, y + m.cell + out),
        Dir::West => (x - out, y + half),
        Dir::East => (x + m.cell + out, y + half),
    }
}

/// The closed side, a wall or the board's edge, straight ahead of a piece that moved from
/// `from` to `to`: what it would bump into if it kept going. A diagonal checks its up or
/// down step first, then its sideways one.
pub fn ran_into(game: &Game, from: Pos, to: Pos) -> Option<Dir> {
    let vertical = match to.row.cmp(&from.row) {
        std::cmp::Ordering::Less => Some(Dir::North),
        std::cmp::Ordering::Greater => Some(Dir::South),
        std::cmp::Ordering::Equal => None,
    };
    let sideways = match to.col.cmp(&from.col) {
        std::cmp::Ordering::Less => Some(Dir::West),
        std::cmp::Ordering::Greater => Some(Dir::East),
        std::cmp::Ordering::Equal => None,
    };
    [vertical, sideways]
        .into_iter()
        .flatten()
        .find(|&dir| to.step(dir).is_none() || !game.walls().is_open(to, dir))
}

/// The pieces, other than the one that moved, on either side of the wall a turn built.
pub fn startled(game: &Game, turn: &LastTurn) -> Vec<(Player, u8)> {
    let Some(dir) = turn.wall else {
        return Vec::new();
    };
    [Some(turn.to), turn.to.step(dir)]
        .into_iter()
        .flatten()
        .filter_map(|pos| game.piece_at(pos))
        .filter(|&piece| piece != (turn.player, turn.piece))
        .collect()
}

/// How far a player has got in choosing their turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Idle,
    Piece(u8),
    /// `breaks`: the piece gets there by spending the wall breaker on the wall between.
    Destination {
        piece: u8,
        to: Pos,
        breaks: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tap {
    Square(Pos),
    /// A side of the chosen destination square.
    Wall(Dir),
    Cancel,
}

/// Advances the selection by one tap; returns the action to send once the turn is complete.
pub fn tap(game: &Game, me: Player, selection: Selection, tap: Tap) -> (Selection, Option<Action>) {
    if game.actor() != Some(me) || tap == Tap::Cancel {
        return (Selection::Idle, None);
    }
    let legal = game.legal_actions(me);
    match (game.phase(), selection, tap) {
        (Phase::Placing, _, Tap::Square(pos)) => {
            let action = Action::Place(pos);
            (Selection::Idle, legal.contains(&action).then_some(action))
        }
        (Phase::Playing, Selection::Destination { piece, to, breaks }, Tap::Wall(dir)) => {
            let wall = Some(dir);
            let action = if breaks {
                Action::Break { piece, to, wall }
            } else {
                Action::Turn { piece, to, wall }
            };
            if legal.contains(&action) {
                (Selection::Idle, Some(action))
            } else {
                (selection, None)
            }
        }
        (Phase::Playing, _, Tap::Square(pos)) => choose_square(game, me, selection, pos, &legal),
        _ => (selection, None),
    }
}

fn choose_square(
    game: &Game,
    me: Player,
    selection: Selection,
    pos: Pos,
    legal: &[Action],
) -> (Selection, Option<Action>) {
    let current = match selection {
        Selection::Piece(piece) | Selection::Destination { piece, .. } => Some(piece),
        Selection::Idle => None,
    };
    if let Some(piece) = current {
        let breaks = game.break_targets(me, piece).contains(&pos);
        if breaks || game.destinations(me, piece).contains(&pos) {
            let bare = if breaks {
                Action::Break {
                    piece,
                    to: pos,
                    wall: None,
                }
            } else {
                Action::Turn {
                    piece,
                    to: pos,
                    wall: None,
                }
            };
            return if legal.contains(&bare) {
                (Selection::Idle, Some(bare))
            } else {
                (
                    Selection::Destination {
                        piece,
                        to: pos,
                        breaks,
                    },
                    None,
                )
            };
        }
    }
    match game.piece_at(pos) {
        // With nothing able to move, a piece's only turn is to stay and wall, so tapping it
        // goes straight to choosing the wall (or takes the turn, if no wall is possible).
        Some((owner, piece)) if owner == me && game.is_stuck(me) => {
            let stays = |a: &Action| matches!(a, Action::Turn { piece: p, to, .. } if *p == piece && *to == pos);
            let bare = Action::Turn {
                piece,
                to: pos,
                wall: None,
            };
            if legal.contains(&bare) {
                (Selection::Idle, Some(bare))
            } else if legal.iter().any(stays) {
                (
                    Selection::Destination {
                        piece,
                        to: pos,
                        breaks: false,
                    },
                    None,
                )
            } else {
                (Selection::Piece(piece), None)
            }
        }
        Some((owner, piece)) if owner == me => (Selection::Piece(piece), None),
        _ => (Selection::Idle, None),
    }
}

/// The end of a game as the results card shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Finale {
    /// "You win!", "Hana wins!" or who shares the win.
    pub headline: String,
    /// Why the game ended, and how a tie on squares was broken.
    pub detail: String,
    pub winners: Vec<Player>,
    /// Every player, most squares first.
    pub standings: Vec<Standing>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub player: Player,
    pub name: String,
    pub squares: u32,
    pub winner: bool,
}

/// The results of a finished game, from this player's side; None while it goes on.
pub fn finale(snapshot: &Snapshot) -> Option<Finale> {
    let Stage::Playing { game, .. } = &snapshot.stage else {
        return None;
    };
    let outcome = game.outcome()?;
    let name = |player: Player| {
        snapshot
            .roster
            .get(player.index())
            .map_or_else(|| "someone".to_owned(), short_name)
    };
    let you_won = outcome.winners.contains(&snapshot.you);
    let headline = match outcome.winners.as_slice() {
        [_] if you_won => "You win!".to_owned(),
        [one] => format!("{} wins!", name(*one)),
        _ if you_won => "You share the win!".to_owned(),
        many => {
            let names: Vec<String> = many.iter().map(|&w| name(w)).collect();
            format!("{} share the win!", names.join(" and "))
        }
    };
    let mut standings: Vec<Standing> = (0..outcome.scores.len())
        .filter_map(|i| u8::try_from(i).ok().map(Player))
        .map(|player| Standing {
            player,
            name: name(player),
            squares: outcome.scores[player.index()],
            winner: outcome.winners.contains(&player),
        })
        .collect();
    let rank = |s: &Standing| (s.squares, outcome.largest[s.player.index()]);
    standings.sort_by_key(|s| std::cmp::Reverse(rank(s)));
    let mut detail = match outcome.reason {
        EndReason::Separated => "Every region belongs to one player.".to_owned(),
        EndReason::OutOfWalls => "Nobody sharing a region has walls left.".to_owned(),
    };
    // A sole winner level on squares with someone won on the larger single region.
    if let [winner] = outcome.winners.as_slice() {
        let best = outcome.scores[winner.index()];
        let level = standings.iter().filter(|s| s.squares == best).count();
        if level > 1 {
            detail.push_str(&format!(
                " Level on squares, so {}'s larger region wins it.",
                name(*winner)
            ));
        }
    }
    Some(Finale {
        headline,
        detail,
        winners: outcome.winners.clone(),
        standings,
    })
}

/// One line telling this player what is happening.
pub fn status_line(snapshot: &Snapshot, selection: Selection) -> String {
    let Stage::Playing { game, .. } = &snapshot.stage else {
        return "Waiting for the host to start".into();
    };
    let name = |player: Player| {
        snapshot
            .roster
            .get(player.index())
            .map_or_else(|| "someone".to_owned(), short_name)
    };
    if let Some(outcome) = game.outcome() {
        let names: Vec<String> = outcome.winners.iter().map(|&w| name(w)).collect();
        return match names.as_slice() {
            [one] => format!("{one} wins!"),
            many => format!("{} share the win", many.join(" and ")),
        };
    }
    match game.actor() {
        Some(actor) if actor == snapshot.you => match (game.phase(), selection) {
            (Phase::Placing, _) => match shape(piece_id(game.pieces(snapshot.you).len())) {
                Shape::Circle => "Your turn: place your circle",
                Shape::Square => "Your turn: place your square",
            }
            .into(),
            (Phase::Playing, Selection::Idle) if game.is_stuck(snapshot.you) => {
                "Your pieces can't move: tap one to build a wall beside it".into()
            }
            (_, Selection::Idle) => "Your turn: pick a piece to move".into(),
            (_, Selection::Piece(piece)) if !game.break_targets(snapshot.you, piece).is_empty() => {
                "Tap a square to move, or ⚡ to break a wall".into()
            }
            (_, Selection::Piece(_)) => "Tap a highlighted square to move there".into(),
            (_, Selection::Destination { breaks: true, .. }) => {
                "Breaking through! Now build a wall".into()
            }
            (_, Selection::Destination { .. }) => {
                "Tap a side of that square to build a wall".into()
            }
        },
        Some(actor) => format!("Waiting for {}...", name(actor)),
        None => String::new(),
    }
}

/// How a seat is named in tight spots: people by first name; computer players in full,
/// since every one of them is "Bot" first.
fn piece_id(count: usize) -> u8 {
    u8::try_from(count).unwrap_or(u8::MAX)
}

pub fn short_name(seat: &SeatInfo) -> String {
    match seat.occupant {
        Occupant::Ai => seat.name.clone(),
        _ => first_name(&seat.name).to_owned(),
    }
}

pub fn first_name(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

/// First and last initials, for seat badges.
pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace();
    let first = words.next().and_then(|w| w.chars().next());
    let last = words.last().and_then(|w| w.chars().next());
    first
        .into_iter()
        .chain(last)
        .flat_map(char::to_uppercase)
        .collect()
}

/// How much later each step away from the closing square fills with its new owner's colour.
pub const RIPPLE_STEP_MS: f32 = 45.0;

/// When a claimed square starts filling: later the farther it is from where the region
/// closed, so the colour floods out from the winning move.
pub fn ripple_delay(origin: Option<Pos>, pos: Pos) -> f32 {
    origin.map_or(0.0, |o| {
        let steps = o.row.abs_diff(pos.row) + o.col.abs_diff(pos.col);
        f32::from(steps) * RIPPLE_STEP_MS
    })
}

/// The next number a score shows on its way to `goal`: up one at a time, so a claim is
/// counted out, but straight down, since only a new game lowers a score.
pub fn count_toward(now: u32, goal: u32) -> u32 {
    if now < goal { now + 1 } else { goal }
}

/// What the room-code boxes keep of what was typed or pasted: letters and digits, in
/// capitals, at most six.
pub fn clean_code(typed: &str) -> String {
    typed
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .take(6)
        .collect()
}

#[cfg(test)]
mod tests {
    use fenceline_core::board::{Dir, Pos};
    use fenceline_core::game::{Action, Game, LastTurn, Player};
    use fenceline_net::{Occupant, SeatInfo, Snapshot, Stage};

    use super::*;

    fn p(row: u8, col: u8) -> Pos {
        Pos::new(row, col).unwrap()
    }

    fn placed() -> Game {
        let mut game = Game::new(2).unwrap();
        for (row, col) in [(0, 0), (6, 6), (6, 0), (0, 6)] {
            let actor = game.actor().unwrap();
            game.apply(actor, Action::Place(p(row, col))).unwrap();
        }
        game
    }

    fn snapshot(game: Game, you: u8) -> Snapshot {
        let seat = |n: u8, name: &str| SeatInfo {
            seat: Player(n),
            name: name.into(),
            occupant: if n == 0 {
                Occupant::Host
            } else {
                Occupant::Guest
            },
            connected: true,
            autoplay: false,
        };
        Snapshot {
            seq: 1,
            capacity: 2,
            you: Player(you),
            roster: vec![seat(0, "Hana Host"), seat(1, "Gil Guest")],
            stage: Stage::Playing {
                game: Box::new(game),
                events: Vec::new(),
            },
        }
    }

    /// A finished game: a wall across the board between rows 4 and 5, closed by Gil's
    /// square, leaves Hana the 28 squares above and Gil the 21 below.
    fn finished() -> Game {
        let mut game = (1..SIZE).fold(placed(), |g, c| g.with_wall(p(4, c), Dir::North));
        let gil = game.actor().unwrap();
        game.apply(
            gil,
            Action::Turn {
                piece: 1,
                to: p(4, 0),
                wall: Some(Dir::North),
            },
        )
        .unwrap();
        game
    }

    #[test]
    fn the_finale_tells_the_winner_they_won() {
        let finale = finale(&snapshot(finished(), 0)).unwrap();
        assert_eq!(finale.headline, "You win!");
        assert_eq!(finale.winners, vec![Player(0)]);
        let rows: Vec<_> = finale
            .standings
            .iter()
            .map(|s| (s.name.as_str(), s.squares, s.winner))
            .collect();
        assert_eq!(rows, vec![("Hana", 28, true), ("Gil", 21, false)]);
    }

    #[test]
    fn the_finale_names_the_winner_to_everyone_else_and_says_why_it_ended() {
        let finale = finale(&snapshot(finished(), 1)).unwrap();
        assert_eq!(finale.headline, "Hana wins!");
        assert_eq!(finale.detail, "Every region belongs to one player.");
    }

    #[test]
    fn no_finale_while_the_game_goes_on() {
        assert!(finale(&snapshot(placed(), 0)).is_none());
    }

    #[test]
    fn board_fits_under_the_players_on_phones_and_desktops() {
        for (w, h) in [
            (360.0, 640.0),
            (640.0, 360.0),
            (1440.0, 900.0),
            (320.0, 568.0),
            (844.0, 390.0),
            (390.0, 844.0),
        ] {
            let m = board_metrics(w, h);
            let side = m.side();
            assert!(m.cell > 10.0 && m.frame >= 3.0, "{w}x{h}: {m:?}");
            assert!(side + PAD * 2.0 <= w, "{w}x{h}: {side}");
            assert!(side + table_chrome(m.wide) <= h, "{w}x{h}: {side}");
        }
        assert!(board_metrics(1440.0, 900.0).side() <= MAX_SIDE);
    }

    #[test]
    fn wide_tables_keep_their_buttons_in_the_top_bar() {
        assert!(board_metrics(1440.0, 900.0).wide);
        assert!(board_metrics(844.0, 390.0).wide);
        assert!(!board_metrics(390.0, 844.0).wide);
        assert!(table_chrome(false) > table_chrome(true));
    }

    #[test]
    fn the_table_is_never_narrower_than_its_board() {
        for (w, h) in [(390.0, 844.0), (1440.0, 900.0), (844.0, 390.0)] {
            let m = board_metrics(w, h);
            assert!(table_width(w, m) >= m.side(), "{w}x{h}");
            assert!(table_width(w, m) <= TABLE_MAX.max(m.side()));
            assert!(table_width(w, m) <= w - PAD * 2.0);
        }
    }

    #[test]
    fn placing_taps_an_empty_square() {
        let game = Game::new(2).unwrap();
        let (sel, action) = tap(&game, Player(0), Selection::Idle, Tap::Square(p(3, 3)));
        assert_eq!(sel, Selection::Idle);
        assert_eq!(action, Some(Action::Place(p(3, 3))));
        let (_, none) = tap(&game, Player(1), Selection::Idle, Tap::Square(p(3, 3)));
        assert_eq!(none, None, "not your turn");
    }

    #[test]
    fn move_then_wall_makes_one_turn() {
        let game = placed();
        let me = Player(1);
        let (sel, a) = tap(&game, me, Selection::Idle, Tap::Square(p(6, 6)));
        assert_eq!((sel, a), (Selection::Piece(0), None));
        let (sel, a) = tap(&game, me, sel, Tap::Square(p(5, 6)));
        assert_eq!(
            (sel, a),
            (
                Selection::Destination {
                    piece: 0,
                    to: p(5, 6),
                    breaks: false,
                },
                None
            )
        );
        let (sel, a) = tap(&game, me, sel, Tap::Wall(Dir::West));
        assert_eq!(sel, Selection::Idle);
        assert_eq!(
            a,
            Some(Action::Turn {
                piece: 0,
                to: p(5, 6),
                wall: Some(Dir::West)
            })
        );
    }

    #[test]
    fn taps_that_do_not_fit_reset_or_switch() {
        let game = placed();
        let me = Player(1);
        let (sel, _) = tap(&game, me, Selection::Piece(0), Tap::Square(p(6, 0)));
        assert_eq!(
            sel,
            Selection::Piece(1),
            "tapping your other piece switches"
        );
        let (sel, _) = tap(&game, me, Selection::Piece(0), Tap::Square(p(3, 3)));
        assert_eq!(sel, Selection::Idle, "out of reach");
        let dest = Selection::Destination {
            piece: 0,
            to: p(6, 6),
            breaks: false,
        };
        let (sel, a) = tap(&game, me, dest, Tap::Wall(Dir::East));
        assert_eq!((sel, a), (dest, None), "border is not a wall choice");
        assert_eq!(tap(&game, me, dest, Tap::Cancel), (Selection::Idle, None));
    }

    #[test]
    fn no_walls_left_sends_the_move_at_once() {
        let game = placed().with_walls_left(Player(1), 0);
        let (sel, a) = tap(&game, Player(1), Selection::Piece(0), Tap::Square(p(5, 6)));
        assert_eq!(sel, Selection::Idle);
        assert_eq!(
            a,
            Some(Action::Turn {
                piece: 0,
                to: p(5, 6),
                wall: None
            })
        );
    }

    /// Seat 1 to play with nothing that can move: its circle walled into a corner, its
    /// square under a wall and against seat 0's square, which still leaves a side to wall.
    fn stuck() -> Game {
        let mut game = Game::new(2).unwrap();
        for (row, col) in [(0, 0), (6, 6), (6, 0), (6, 1)] {
            let actor = game.actor().unwrap();
            game.apply(actor, Action::Place(p(row, col))).unwrap();
        }
        game.with_wall(p(6, 6), Dir::North)
            .with_wall(p(6, 6), Dir::West)
            .with_wall(p(6, 0), Dir::North)
    }

    #[test]
    fn tapping_a_stuck_piece_goes_straight_to_its_wall() {
        let (selection, action) = tap(&stuck(), Player(1), Selection::Idle, Tap::Square(p(6, 0)));
        assert_eq!(
            selection,
            Selection::Destination {
                piece: 1,
                to: p(6, 0),
                breaks: false,
            }
        );
        assert_eq!(action, None);
    }

    #[test]
    fn a_piece_with_no_side_to_wall_is_only_picked() {
        let (selection, _) = tap(&stuck(), Player(1), Selection::Idle, Tap::Square(p(6, 6)));
        assert_eq!(selection, Selection::Piece(0));
    }

    #[test]
    fn the_status_line_says_when_nothing_can_move() {
        assert_eq!(
            status_line(&snapshot(stuck(), 1), Selection::Idle),
            "Your pieces can't move: tap one to build a wall beside it"
        );
    }

    #[test]
    fn status_line_speaks_to_each_player() {
        let snap = snapshot(placed(), 1);
        assert_eq!(
            status_line(&snap, Selection::Idle),
            "Your turn: pick a piece to move"
        );
        assert_eq!(
            status_line(&snap, Selection::Piece(0)),
            "Tap a highlighted square to move there"
        );
        assert_eq!(
            status_line(
                &snap,
                Selection::Destination {
                    piece: 0,
                    to: p(5, 6),
                    breaks: false,
                }
            ),
            "Tap a side of that square to build a wall"
        );
        assert_eq!(
            status_line(&snapshot(placed(), 0), Selection::Idle),
            "Waiting for Gil..."
        );
        assert_eq!(
            status_line(&snapshot(Game::new(2).unwrap(), 0), Selection::Idle),
            "Your turn: place your circle"
        );
    }

    #[test]
    fn first_names_and_initials() {
        assert_eq!(first_name("Gil Guest"), "Gil");
        assert_eq!(initials("Hana Host"), "HH");
        assert_eq!(initials("Bot Ada"), "BA");
        assert_eq!(initials("Cy"), "C");
    }

    #[test]
    fn squares_touch_across_thin_lines_inside_the_frame() {
        let m = Metrics {
            cell: 40.0,
            line: 2.0,
            frame: 6.0,
            wide: false,
        };
        let p = |r, c| Pos::new(r, c).unwrap();
        assert_eq!(square_origin(m, p(0, 0)), (6.0, 6.0));
        assert_eq!(square_origin(m, p(2, 1)), (48.0, 90.0));
        let (x, _) = square_origin(m, p(0, SIZE - 1));
        assert_eq!(x + m.cell + m.frame, m.side());
    }

    #[test]
    fn an_edge_sits_in_the_line_between_its_squares() {
        let m = Metrics {
            cell: 40.0,
            line: 2.0,
            frame: 6.0,
            wide: false,
        };
        let p = |r, c| Pos::new(r, c).unwrap();
        // The middle of the line between (0, 0) and (0, 1), halfway down the square.
        assert_eq!(edge_center(m, p(0, 1), Dir::West), (47.0, 26.0));
        assert_eq!(edge_center(m, p(0, 0), Dir::East), (47.0, 26.0));
        assert_eq!(edge_center(m, p(1, 0), Dir::North), (26.0, 47.0));
    }

    #[test]
    fn walls_are_thick_enough_to_see_and_tap() {
        for (w, h) in [(390.0, 844.0), (1440.0, 900.0)] {
            let m = board_metrics(w, h);
            assert!(
                m.wall() >= 5.0 && m.wall() < m.cell / 4.0,
                "{w}x{h}: {}",
                m.wall()
            );
            assert!(m.wall_target() >= 24.0, "{w}x{h}: {}", m.wall_target());
        }
    }

    #[test]
    fn the_board_grows_past_its_old_limit_on_a_big_screen() {
        assert!(board_metrics(1440.0, 900.0).side() > 700.0);
        assert!(board_metrics(2560.0, 1440.0).side() <= MAX_SIDE);
    }

    #[test]
    fn computer_seats_keep_their_full_name() {
        let seat = |name: &str, occupant| SeatInfo {
            seat: Player(1),
            name: name.into(),
            occupant,
            connected: true,
            autoplay: false,
        };
        assert_eq!(short_name(&seat("Bot Ada", Occupant::Ai)), "Bot Ada");
        assert_eq!(short_name(&seat("Gil Guest", Occupant::Guest)), "Gil");
    }

    #[test]
    fn claimed_squares_fill_outward_from_the_closing_square() {
        let at = |row, col| Pos::new(row, col).unwrap();
        assert_eq!(ripple_delay(Some(at(2, 2)), at(2, 2)), 0.0);
        assert_eq!(ripple_delay(Some(at(2, 2)), at(3, 4)), 3.0 * RIPPLE_STEP_MS);
        assert_eq!(ripple_delay(None, at(3, 4)), 0.0);
    }

    #[test]
    fn scores_count_up_one_at_a_time_and_drop_at_once() {
        assert_eq!(count_toward(3, 7), 4);
        assert_eq!(count_toward(7, 7), 7);
        assert_eq!(count_toward(9, 0), 0);
    }

    #[test]
    fn a_piece_runs_into_the_wall_or_edge_ahead_of_it() {
        let game = placed().with_wall(p(3, 4), Dir::East);
        assert_eq!(
            ran_into(&game, p(1, 3), p(0, 3)),
            Some(Dir::North),
            "the board's edge"
        );
        assert_eq!(ran_into(&game, p(3, 3), p(3, 4)), Some(Dir::East), "a wall");
        assert_eq!(ran_into(&game, p(3, 3), p(3, 2)), None, "open ahead");
        assert_eq!(ran_into(&game, p(3, 3), p(3, 3)), None, "no move");
    }

    #[test]
    fn a_diagonal_runs_into_whichever_side_ahead_is_closed() {
        let game = placed().with_wall(p(2, 2), Dir::West);
        assert_eq!(ran_into(&game, p(3, 3), p(2, 2)), Some(Dir::West));
        assert_eq!(ran_into(&game, p(2, 2), p(1, 3)), None);
    }

    #[test]
    fn a_new_wall_startles_the_pieces_beside_it_but_not_the_mover() {
        let game = placed();
        let turn = |to: Pos, wall| LastTurn {
            player: Player(0),
            piece: 0,
            from: p(1, 5),
            to,
            wall,
            claimed: vec![0, 0],
            broke: false,
        };
        // Snake placement leaves player 0's square at (0, 6): the mover's own other piece
        // jumps too.
        assert_eq!(
            startled(&game, &turn(p(0, 5), Some(Dir::East))),
            vec![(Player(0), 1)]
        );
        assert_eq!(
            startled(&game, &turn(p(5, 6), Some(Dir::South))),
            vec![(Player(1), 0)]
        );
        assert!(startled(&game, &turn(p(0, 5), None)).is_empty());
        // Player 0's circle stands at (0, 0), but it is the piece that just moved there.
        let mover = LastTurn {
            from: p(1, 1),
            ..turn(p(0, 0), Some(Dir::East))
        };
        assert!(startled(&game, &mover).is_empty());
    }

    /// Three players in play, player 1 to move; their circle at (0,6) has a wall to its west.
    fn three() -> Game {
        let mut game = Game::new(3).unwrap();
        for (row, col) in [(0, 0), (0, 6), (6, 6), (6, 0), (3, 6), (3, 0)] {
            let actor = game.actor().unwrap();
            game.apply(actor, Action::Place(p(row, col))).unwrap();
        }
        game.with_wall(p(0, 6), Dir::West)
    }

    #[test]
    fn tapping_across_a_wall_breaks_through_it() {
        let game = three();
        let me = Player(1);
        let (sel, _) = tap(&game, me, Selection::Idle, Tap::Square(p(0, 6)));
        let (sel, a) = tap(&game, me, sel, Tap::Square(p(0, 5)));
        assert_eq!(
            (sel, a),
            (
                Selection::Destination {
                    piece: 0,
                    to: p(0, 5),
                    breaks: true
                },
                None
            )
        );
        let (sel, a) = tap(&game, me, sel, Tap::Wall(Dir::South));
        assert_eq!(sel, Selection::Idle);
        assert_eq!(
            a,
            Some(Action::Break {
                piece: 0,
                to: p(0, 5),
                wall: Some(Dir::South)
            })
        );
    }

    #[test]
    fn the_status_line_offers_the_breaker_and_names_a_break() {
        let mut snap = snapshot(three(), 1);
        snap.roster.push(snap.roster[1].clone());
        assert_eq!(
            status_line(&snap, Selection::Piece(0)),
            "Tap a square to move, or ⚡ to break a wall"
        );
        let breaking = Selection::Destination {
            piece: 0,
            to: p(0, 5),
            breaks: true,
        };
        assert_eq!(
            status_line(&snap, breaking),
            "Breaking through! Now build a wall"
        );
    }

    #[test]
    fn typed_codes_keep_six_capital_letters_and_digits() {
        assert_eq!(clean_code("ab c-2d"), "ABC2D");
        assert_eq!(clean_code("abc2345678"), "ABC234");
        assert_eq!(clean_code("é!"), "");
    }
}
