//! The table during a game: board, status line, scores, and the game-over panel.
//!
//! The board is a flex grid of alternating rows: wall rows (posts and horizontal wall
//! slots) and square rows (vertical wall slots and squares), so walls sit on the edges
//! between squares with no absolute positioning.

use std::time::Duration;

use fenceline_core::board::{Dir, Pos, SIZE, Walls};
use fenceline_core::game::{Game, LastTurn, Phase, Player};
use fenceline_core::rules::{Shape, shape};
use fenceline_net::{Occupant, SeatInfo, Snapshot, Stage};
use nsh_core::prelude::*;

use super::model::{
    Metrics, PAD, Selection, TOP_BAR, Tap, board_metrics, count_toward, edge_center, ran_into,
    ripple_delay, short_name, square_origin, startled, status_line, table_width, tap,
};
use super::notice;
use super::style::{
    DISPLAY, backdrop, board_frame, bone, bone_ink, button, grid_line, ink, piece_lifted,
    piece_shadow, seat_color, seat_light, square, wall, wall_glow,
};
use crate::session::{Command, Controller, Intent, Role};

/// Everything the board's pieces read, shared as cheap copyable handles.
#[derive(Clone, Copy)]
struct Board {
    controller: Controller,
    game: Memo<Option<Game>>,
    me: Memo<Player>,
    /// Who has each square's region to themselves, by `Pos::index`.
    owners: Memo<Vec<Option<Player>>>,
    /// The turn just played, so everyone can see what changed.
    last: Memo<Option<LastTurn>>,
    seq: Memo<u64>,
    /// The selection and the snapshot it was made on; stale once a new snapshot arrives.
    selection: Signal<(u64, Selection)>,
    metrics: Memo<Metrics>,
    /// Flips every breath; the pieces of the player whose turn it is swell and settle with it.
    breath: Signal<bool>,
    /// The wall a piece just ran into, by edge id, counted so the same wall can be hit twice.
    bumped: Signal<(u64, Option<u8>)>,
    /// Whether the results card shows over a finished game.
    results: Signal<bool>,
}

impl Board {
    fn selection(&self) -> Selection {
        let (seq, selection) = self.selection.get();
        if seq == self.seq.get() {
            selection
        } else {
            Selection::Idle
        }
    }

    fn press(&self, input: Tap) {
        let Some(game) = self.game.get_untracked() else {
            return;
        };
        let current = self.selection.get_untracked();
        let selection = if current.0 == self.seq.get_untracked() {
            current.1
        } else {
            Selection::Idle
        };
        let (next, action) = tap(&game, self.me.get_untracked(), selection, input);
        self.selection.set((self.seq.get_untracked(), next));
        if let Some(action) = action {
            self.controller.command(Command::Act(action));
        }
    }

    fn reach(&self) -> Vec<Pos> {
        let piece = match self.selection() {
            Selection::Piece(piece) | Selection::Destination { piece, .. } => piece,
            Selection::Idle => return Vec::new(),
        };
        self.game
            .with(|g| g.as_ref().map(|g| g.destinations(self.me.get(), piece)))
            .unwrap_or_default()
    }

    /// Squares the selected piece could break through a wall to reach.
    fn targets(&self) -> Vec<Pos> {
        let piece = match self.selection() {
            Selection::Piece(piece) | Selection::Destination { piece, .. } => piece,
            Selection::Idle => return Vec::new(),
        };
        self.game
            .with(|g| g.as_ref().map(|g| g.break_targets(self.me.get(), piece)))
            .unwrap_or_default()
    }

    /// The wall the chosen move would break, as its edge id.
    fn breaking(&self) -> Option<u8> {
        let Selection::Destination {
            piece,
            to,
            breaks: true,
        } = self.selection()
        else {
            return None;
        };
        let from = self.game.with(|g| {
            g.as_ref()
                .and_then(|g| g.pieces(self.me.get()).get(usize::from(piece)).copied())
        })?;
        let dir = Dir::ALL.into_iter().find(|&d| from.step(d) == Some(to))?;
        Walls::edge_id(from, dir)
    }

    fn is_breaking(&self, pos: Pos, dir: Dir) -> bool {
        self.breaking().is_some() && self.breaking() == Walls::edge_id(pos, dir)
    }

    fn destination(&self) -> Option<Pos> {
        match self.selection() {
            Selection::Destination { to, .. } => Some(to),
            _ => None,
        }
    }

    fn wall_owner(&self, pos: Pos, dir: Dir) -> Option<Player> {
        self.game
            .with(|g| g.as_ref().and_then(|g| g.wall_owner(pos, dir)))
    }

    fn walled(&self, pos: Pos, dir: Dir) -> bool {
        self.game
            .with(|g| g.as_ref().is_some_and(|g| !g.walls().is_open(pos, dir)))
    }

    /// The side of the chosen destination this wall slot is, when it can take a wall.
    fn wall_choice(&self, pos: Pos, dir: Dir) -> Option<Dir> {
        let to = self.destination()?;
        if self.walled(pos, dir) && !self.is_breaking(pos, dir) {
            return None;
        }
        if to == pos {
            return Some(dir);
        }
        let other = pos.step(dir)?;
        (to == other).then(|| opposite(dir))
    }
}

/// Plays the clack whenever a turn builds a wall, from any player, but not for the walls
/// already standing when the board first shows.
fn wall_sounds(board: Board) {
    let heard = std::cell::Cell::new(None);
    effect(move || {
        let turn = board
            .last
            .with(|l| l.as_ref().map(|l| (l.player, l.piece, l.to, l.wall)));
        let first = heard.replace(Some(turn)).is_none();
        if let Some((player, _, to, Some(_))) = turn
            && !first
        {
            super::sound::wall(player.0.wrapping_add(to.row).wrapping_add(to.col));
        }
    });
}

fn opposite(dir: Dir) -> Dir {
    match dir {
        Dir::North => Dir::South,
        Dir::South => Dir::North,
        Dir::East => Dir::West,
        Dir::West => Dir::East,
    }
}

fn clear() -> AdaptiveColor {
    square().opacity(0.0)
}

pub fn screen(controller: Controller, snapshot: Memo<Option<Snapshot>>) -> impl IntoElement {
    let game = computed(move || {
        snapshot.with(|s| match s.as_ref().map(|s| &s.stage) {
            Some(Stage::Playing { game, .. }) => Some((**game).clone()),
            _ => None,
        })
    });
    let owners = computed(move || {
        game.with(|g| {
            let mut owners = vec![None; usize::from(SIZE) * usize::from(SIZE)];
            let playing = g.iter().filter(|g| g.phase() != Phase::Placing);
            for region in playing.flat_map(Game::regions) {
                for pos in &region.squares {
                    owners[pos.index()] = region.sole_owner();
                }
            }
            owners
        })
    });
    let board = Board {
        controller,
        game,
        me: computed(move || snapshot.with(|s| s.as_ref().map_or(Player(0), |s| s.you))),
        owners,
        last: computed(move || game.with(|g| g.as_ref().and_then(|g| g.last_turn().cloned()))),
        seq: computed(move || snapshot.with(|s| s.as_ref().map_or(0, |s| s.seq))),
        selection: signal((0, Selection::Idle)),
        metrics: computed(|| {
            let size = window();
            board_metrics(size.width.0, size.height.0)
        }),
        breath: signal(false),
        bumped: signal((0, None)),
        results: signal(true),
    };
    if !reduce_motion() {
        spawn(async move {
            loop {
                timer(Duration::from_millis(BREATH_MS)).await;
                board.breath.update(|b| *b = !*b);
            }
        });
    }
    wall_sounds(board);
    let wide = move || board.metrics.get().wide;
    let width = move || px(table_width(window().width.0, board.metrics.get()));
    view()
        .flex_1()
        .relative()
        .items_center()
        .p(px(PAD))
        .gap(px(PAD))
        .child(top_bar(board, snapshot).w(width))
        .child(
            view()
                .flex_1()
                .items_center()
                .justify_center()
                .gap_2()
                .child(status(board, snapshot))
                .child(grid(board)),
        )
        .child(when(move || !wide(), move || table_actions(board).w(width)))
        .child(
            // Errors float over the board rather than pushing it out of the window.
            view()
                .absolute()
                .top(px(TOP_BAR + 2.0 * PAD))
                .left(px(0.0))
                .right(px(0.0))
                .items_center()
                .pointer_events(PointerEvents::BoxNone)
                .child(view().w(width).child(notice(controller))),
        )
        .child(super::finale::overlay(controller, snapshot, board.results))
}

fn status(board: Board, snapshot: Memo<Option<Snapshot>>) -> impl IntoElement {
    text(move || {
        let selection = board.selection();
        snapshot.with(|s| {
            s.as_ref()
                .map(|s| status_line(s, selection))
                .unwrap_or_default()
        })
    })
    .text_lg()
    .font_weight(FontWeight::BOLD)
    .text_color(ink)
    .text_center()
}

/// The board: touching squares split by thin lines inside a frame, then walls on the edges
/// between them, then the pieces. Each layer takes only the taps meant for it.
fn grid(board: Board) -> impl IntoElement {
    let line = move || px(board.metrics.get().line);
    let rows = (0..SIZE).map(move |r| {
        view()
            .flex_row()
            .gap(line)
            .children(
                (0..SIZE)
                    .map(move |c| square_view(board, Pos { row: r, col: c }).into_element())
                    .collect::<Vec<_>>(),
            )
            .into_element()
    });
    // Every edge between two squares, once: the north and west sides of each square that
    // has a neighbour there.
    let edges = (0..SIZE).flat_map(move |r| {
        (0..SIZE).flat_map(move |c| {
            let pos = Pos { row: r, col: c };
            let north = (r > 0).then(|| wall_view(board, pos, Dir::North).into_element());
            let west = (c > 0).then(|| wall_view(board, pos, Dir::West).into_element());
            north.into_iter().chain(west)
        })
    });
    let players = board
        .game
        .with_untracked(|g| g.as_ref().map_or(0, Game::players));
    let tokens = (0..players).flat_map(move |p| {
        let player = Player(u8::try_from(p).unwrap_or(0));
        (0..2).map(move |i| token(board, player, i).into_element())
    });
    let layer = move || {
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size(move || px(board.metrics.get().side()))
    };
    view()
        .relative()
        .p(move || px(board.metrics.get().frame))
        .rounded(move || px(board.metrics.get().frame * 1.5))
        .bg(board_frame)
        .shadow_xl()
        .child(
            view()
                .gap(line)
                .bg(grid_line)
                .children(rows.collect::<Vec<_>>()),
        )
        // Walls take taps only where one may be built; the squares under them get the rest.
        .child(
            layer()
                .pointer_events(PointerEvents::BoxNone)
                .children(edges.collect::<Vec<_>>()),
        )
        // Pieces live in their own layer, one view each for the whole game, so a move can
        // slide; taps fall through to the squares underneath.
        .child(
            layer()
                .pointer_events(PointerEvents::None)
                .children(tokens.collect::<Vec<_>>()),
        )
}

/// One piece, slid to its square. It lifts a little while it travels, and while it is its
/// player's turn and nothing is happening to it, it breathes. It only starts sliding once it
/// has been on the board for a moment, so a newly placed piece pops in where it lands.
fn token(board: Board, player: Player, index: u8) -> impl IntoElement {
    let home = move || {
        board.game.with(|g| {
            g.as_ref()
                .and_then(|g| g.pieces(player).get(usize::from(index)).copied())
        })
    };
    let previewing = move || match board.selection() {
        Selection::Destination { piece, to, .. } if player == board.me.get() && piece == index => {
            Some(to)
        }
        _ => None,
    };
    let at = move || previewing().or_else(home);
    let selected = move || player == board.me.get() && board.selection() == Selection::Piece(index);
    let settled = signal(false);
    effect(move || {
        if home().is_some() {
            if !settled.get_untracked() {
                spawn(async move {
                    timer(Duration::from_millis(80)).await;
                    settled.set(home().is_some());
                });
            }
        } else {
            settled.set(false);
        }
    });
    let lifted = lifted_while_moving(at, settled);
    let acting = move || board.game.with(|g| g.as_ref().and_then(Game::actor)) == Some(player);
    let breathing = move || acting() && !selected() && previewing().is_none() && !lifted.get();
    let offset = move |horizontal: bool| {
        let m = board.metrics.get();
        let (x, y) = at().map_or((0.0, 0.0), |pos| square_origin(m, pos));
        px(if horizontal { x } else { y })
    };
    let size = move || board.metrics.get().cell * 0.62;
    let inner = view()
        .size(move || px(size()))
        .rounded(move || px(corner(size(), index)))
        .border_2()
        .bg_linear_to_br()
        .gradient_from(move || seat_light(player))
        .gradient_to(move || seat_color(player))
        .shadow(piece_shadow())
        .style_when(move || lifted.get(), |s| s.shadow(piece_lifted()))
        .border_color(move || if selected() { ink() } else { clear() })
        // Hidden pieces wait in the corner, shrunk; fade them out too, or their shadow and
        // highlight show as a speck there.
        .opacity(move || if home().is_some() { 1.0_f32 } else { 0.0_f32 })
        .scale(move || match home() {
            None => HIDDEN_SCALE,
            Some(_) if lifted.get() => LIFT_SCALE,
            Some(_) if selected() => SELECTED_SCALE,
            Some(_) => 1.0,
        })
        .transition_all()
        .duration(POP_MS)
        .ease_bezier(0.34, 1.56, 0.64, 1.0);
    // The breath has its own slow transition, apart from the quick pops; each piece starts
    // its breath a little after the one before, so they never pulse in step.
    let breath = view()
        .items_center()
        .justify_center()
        .scale(move || {
            if breathing() && board.breath.get() {
                BREATH_SCALE
            } else {
                1.0
            }
        })
        .transition_transform()
        .duration(BREATH_MS as f32)
        .delay(f32::from(index) * BREATH_MS as f32 * 0.35)
        .ease_in_out()
        .child(inner);
    let pose = moments(board, player, index);
    let cell = move || board.metrics.get().cell;
    let fx = view()
        .items_center()
        .justify_center()
        .translate_x(move || px(pose.get().0.dx * cell()))
        .translate_y(move || px(pose.get().0.dy * cell()))
        .scale_x(move || pose.get().0.sx)
        .scale_y(move || pose.get().0.sy)
        .transition_transform()
        .duration(move || pose.get().1)
        .ease_out()
        .child(breath);
    view()
        .absolute()
        .size(move || px(board.metrics.get().cell))
        .items_center()
        .justify_center()
        .translate_x(move || offset(true))
        .translate_y(move || offset(false))
        .transition_transform()
        .duration(move || if settled.get() { SLIDE_MS } else { 0.0 })
        .ease_in_out()
        .child(fx)
}

/// A piece's offset (in cells) and squash for a moment of play, over where it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    dx: f32,
    dy: f32,
    sx: f32,
    sy: f32,
}

const REST: Pose = Pose {
    dx: 0.0,
    dy: 0.0,
    sx: 1.0,
    sy: 1.0,
};

/// One pose of a moment and how long the piece takes to reach it, in milliseconds.
type Beat = (Pose, f32);

/// The moments a piece plays after a turn, as poses for its own layer:
/// - the piece that moved squashes into the wall or edge ahead of it and bounces back off
///   it, or, with nothing ahead, lands with a little squash;
/// - a piece beside a wall that just went up jumps;
/// - the pieces of a player whose turn claimed squares hop twice.
fn moments(board: Board, player: Player, index: u8) -> Signal<Beat> {
    let pose = signal((REST, 0.0));
    let runs = signal(0_u64);
    let owner = Owner::current();
    let seen = std::cell::Cell::new(None);
    effect(move || {
        let turn = board.last.get();
        let key = turn
            .as_ref()
            .map(|t| (t.player, t.piece, t.from, t.to, t.wall));
        // The turn already played when the board first shows is not played again.
        if seen.replace(Some(key)).is_none_or(|before| before == key) || reduce_motion() {
            return;
        }
        let (Some(turn), Some(game)) = (turn, board.game.get_untracked()) else {
            return;
        };
        let me = (player, index);
        let mut beats = Vec::new();
        if (turn.player, turn.piece) == me && turn.from != turn.to {
            if let Some(dir) = ran_into(&game, turn.from, turn.to) {
                beats = ricochet(dir);
                let edge = Walls::edge_id(turn.to, dir);
                owner.run(|| {
                    spawn(async move {
                        timer(SLIDE + Duration::from_millis(80)).await;
                        board.bumped.update(|(n, e)| {
                            *n += 1;
                            *e = edge;
                        });
                    })
                });
            } else {
                beats = landing();
            }
        } else if startled(&game, &turn).contains(&me) {
            beats.push((REST, 60.0));
            beats.extend(hop(0.14));
        }
        if turn.claimed.get(player.index()).is_some_and(|&n| n > 0) {
            beats.push((REST, 420.0));
            beats.extend(hop(0.22));
            beats.extend(hop(0.15));
        }
        if beats.is_empty() {
            return;
        }
        let id = runs.get_untracked() + 1;
        runs.set(id);
        owner.run(|| {
            spawn(async move {
                timer(SLIDE).await;
                for beat in beats {
                    if runs.get_untracked() != id {
                        return;
                    }
                    pose.set(beat);
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    timer(Duration::from_millis(beat.1 as u64)).await;
                }
            })
        });
    });
    pose
}

/// Squash into the closed side `dir`, spring back off it, settle.
fn ricochet(dir: Dir) -> Vec<Beat> {
    let (ux, uy) = match dir {
        Dir::North => (0.0, -1.0),
        Dir::South => (0.0, 1.0),
        Dir::West => (-1.0, 0.0),
        Dir::East => (1.0, 0.0),
    };
    // Squashed along the way it was going, and bulging across it.
    let squash = |along: f32, across: f32| {
        if uy == 0.0 {
            (along, across)
        } else {
            (across, along)
        }
    };
    let (sx, sy) = squash(0.78, 1.14);
    let (rx, ry) = squash(1.07, 0.95);
    vec![
        (
            Pose {
                dx: ux * 0.17,
                dy: uy * 0.17,
                sx,
                sy,
            },
            90.0,
        ),
        (
            Pose {
                dx: -ux * 0.1,
                dy: -uy * 0.1,
                sx: rx,
                sy: ry,
            },
            170.0,
        ),
        (
            Pose {
                dx: ux * 0.03,
                dy: uy * 0.03,
                ..REST
            },
            130.0,
        ),
        (REST, 170.0),
    ]
}

/// A soft landing: flattened for a moment, then a little tall, then still.
fn landing() -> Vec<Beat> {
    vec![
        (
            Pose {
                sx: 1.12,
                sy: 0.88,
                ..REST
            },
            90.0,
        ),
        (
            Pose {
                sx: 0.97,
                sy: 1.04,
                ..REST
            },
            120.0,
        ),
        (REST, 140.0),
    ]
}

/// A jump `height` cells high: stretched on the way up, squashed as it lands.
fn hop(height: f32) -> Vec<Beat> {
    vec![
        (
            Pose {
                dy: -height,
                sx: 0.94,
                sy: 1.08,
                ..REST
            },
            150.0,
        ),
        (
            Pose {
                sx: 1.1,
                sy: 0.9,
                ..REST
            },
            120.0,
        ),
        (REST, 160.0),
    ]
}

/// True for a slide's length each time the square a piece shows on changes, after it has
/// first settled; a move played and a move previewed both lift it.
fn lifted_while_moving(
    at: impl Fn() -> Option<Pos> + Copy + 'static,
    settled: Signal<bool>,
) -> Signal<bool> {
    let lifted = signal(false);
    let moves = signal(0_u64);
    // The timer belongs to the piece, not the effect: the next move re-runs the effect, and
    // that would cancel a timer it owned.
    let owner = Owner::current();
    effect(move || {
        if at().is_none() || !settled.get_untracked() {
            return;
        }
        let id = moves.get_untracked() + 1;
        moves.set(id);
        lifted.set(true);
        owner.run(|| {
            spawn(async move {
                timer(SLIDE).await;
                if moves.get_untracked() == id {
                    lifted.set(false);
                }
            })
        });
    });
    lifted
}

/// How long a piece or wall takes to pop in; the curve overshoots a little, then settles.
const POP_MS: f32 = 320.0;
/// How long a piece takes to slide to its new square.
const SLIDE_MS: f32 = 280.0;
const SLIDE: Duration = Duration::from_millis(280);
/// How much bigger a piece looks while it travels, and while it is picked.
const LIFT_SCALE: f32 = 1.14;
const SELECTED_SCALE: f32 = 1.08;
/// One breath in or out, and how far a breathing piece swells.
const BREATH_MS: u64 = 1400;
const BREATH_SCALE: f32 = 1.07;
/// How long the ring a new wall throws out takes to fade.
const BURST_MS: f32 = 520.0;
/// Small rather than zero: a zero scale is a singular matrix, which browsers cannot
/// interpolate from, so the pop would jump instead of animating.
const HIDDEN_SCALE: f32 = 0.05;
/// How long a claimed square takes to fill with its owner's colour.
const CLAIM_MS: f32 = 450.0;
/// How often a score counts up by one.
const COUNT_MS: u64 = 70;
/// How long "+N" stays beside a score after a claim.
const BADGE_SHOWN: Duration = Duration::from_millis(2500);

/// The wall on side `dir` of `pos`: built, in its builder's colour; a choice for the turn
/// being played, which a tap anywhere near the line builds; or nothing at all. A new wall
/// grows out from its middle and throws a ring of its colour.
fn wall_view(board: Board, pos: Pos, dir: Dir) -> impl IntoElement {
    let horizontal = matches!(dir, Dir::North | Dir::South);
    let choice = move || board.wall_choice(pos, dir);
    let built = move || board.walled(pos, dir);
    let breaking = move || board.is_breaking(pos, dir);
    let newest = move || {
        board.last.with(|l| {
            let l = l.as_ref()?;
            let id = Walls::edge_id(l.to, l.wall?)?;
            (Walls::edge_id(pos, dir) == Some(id)).then_some(l.player)
        })
    };
    let color = move || match (built(), board.wall_owner(pos, dir)) {
        _ if breaking() => wall().opacity(0.2),
        (true, Some(owner)) => seat_color(owner),
        (true, None) => wall(),
        (false, _) => bone().opacity(0.55),
    };
    let shown = move || (built() && !breaking()) || choice().is_some() || breaking();
    let ring = burst_ring(board, newest, horizontal);
    // The tap area: the wall's length, and wide across the line so a finger finds it.
    let target = move || {
        let m = board.metrics.get();
        let (w, h) = wall_bar(m, horizontal, m.wall_target());
        let (cx, cy) = edge_center(m, pos, dir);
        (w, h, px(cx - w.0 / 2.0), px(cy - h.0 / 2.0))
    };
    let bar = move || {
        let m = board.metrics.get();
        wall_bar(m, horizontal, m.wall())
    };
    let grown = move || if shown() { 1.0_f32 } else { HIDDEN_SCALE };
    let line = view()
        .w(move || bar().0)
        .h(move || bar().1)
        .rounded_full()
        .bg(color)
        .opacity(move || if shown() { 1.0_f32 } else { 0.0_f32 })
        .transition_all()
        .duration(POP_MS)
        .ease_bezier(0.34, 1.56, 0.64, 1.0);
    // Shadows are not reactive, so each seat's glow is its own layer.
    let line = (0..4_u8).fold(line, |line, seat| {
        line.style_when(
            move || newest() == Some(Player(seat)),
            move |s| s.shadow(wall_glow(Player(seat))),
        )
    });
    // Hit by a piece, the wall thickens for a moment and springs back.
    let hit = signal(false);
    let owner = Owner::current();
    effect(move || {
        let (n, edge) = board.bumped.get();
        if n == 0 || edge.is_none() || edge != Walls::edge_id(pos, dir) {
            return;
        }
        hit.set(true);
        owner.run(|| {
            spawn(async move {
                timer(Duration::from_millis(90)).await;
                hit.set(false);
            })
        });
    });
    let across = move || if hit.get() { 1.9_f32 } else { 1.0_f32 };
    let line = if horizontal {
        line.scale_x(grown).scale_y(across)
    } else {
        line.scale_y(grown).scale_x(across)
    };
    view()
        .absolute()
        .w(move || target().0)
        .h(move || target().1)
        .translate_x(move || target().2)
        .translate_y(move || target().3)
        .items_center()
        .justify_center()
        .pointer_events(move || {
            if choice().is_some() {
                PointerEvents::Auto
            } else {
                PointerEvents::None
            }
        })
        .role(AccessibilityRole::Button)
        .label(edge_label(pos, dir))
        .on_press(move || {
            if let Some(side) = choice() {
                board.press(Tap::Wall(side));
            }
        })
        .child(ring)
        .child(line)
}

/// A wall's bar along an edge, `thickness` across it, overlapping the joints at each end.
fn wall_bar(m: Metrics, horizontal: bool, thickness: f32) -> (Points, Points) {
    let along = px(m.cell + m.wall());
    if horizontal {
        (along, px(thickness))
    } else {
        (px(thickness), along)
    }
}

/// The ring a new wall throws out in its builder's colour: shown at once, then spread and
/// faded; invisible otherwise.
fn burst_ring(
    board: Board,
    newest: impl Fn() -> Option<Player> + Copy + 'static,
    horizontal: bool,
) -> impl IntoElement {
    let burst = signal(0_u8);
    let bursts = signal(0_u64);
    let owner = Owner::current();
    effect(move || {
        if newest().is_none() || reduce_motion() {
            return;
        }
        let id = bursts.get_untracked() + 1;
        bursts.set(id);
        burst.set(1);
        owner.run(|| {
            spawn(async move {
                timer(Duration::from_millis(30)).await;
                if bursts.get_untracked() == id {
                    burst.set(2);
                }
            })
        });
    });
    let bar = move || {
        let m = board.metrics.get();
        wall_bar(m, horizontal, m.wall())
    };
    view()
        .absolute()
        .w(move || bar().0)
        .h(move || bar().1)
        .rounded_full()
        .bg(move || newest().map_or_else(clear, seat_color))
        .opacity(move || if burst.get() == 1 { 0.7_f32 } else { 0.0_f32 })
        .scale(move || if burst.get() == 2 { 2.4_f32 } else { 1.0_f32 })
        .transition_all()
        .duration(move || if burst.get() == 2 { BURST_MS } else { 0.0 })
        .ease_out()
}

/// What a screen reader says for the wall on side `dir` of `pos`.
fn edge_label(pos: Pos, dir: Dir) -> String {
    let side = match dir {
        Dir::North => "top",
        Dir::South => "bottom",
        Dir::East => "right",
        Dir::West => "left",
    };
    format!(
        "Wall on the {side} of row {}, column {}",
        pos.row + 1,
        pos.col + 1
    )
}

fn square_view(board: Board, pos: Pos) -> impl IntoElement {
    let reachable = move || board.reach().contains(&pos);
    let target = move || board.targets().contains(&pos);
    let is_destination = move || board.destination() == Some(pos);
    let owner = move || board.owners.with(|o| o[pos.index()]);
    // Footprints of the last move: the squares its piece left and crossed.
    let trail = move || {
        board.last.with(|l| {
            l.as_ref()
                .filter(|l| l.path().contains(&pos))
                .map(|l| l.player)
        })
    };
    let size = move || px(board.metrics.get().cell);
    view()
        .size(size)
        .border_2()
        .items_center()
        .justify_center()
        .role(AccessibilityRole::Button)
        .label(format!("Row {}, column {}", pos.row + 1, pos.col + 1))
        .bg(move || match owner() {
            Some(owner) => seat_color(owner).opacity(0.4),
            None => square(),
        })
        .transition_colors()
        .duration(CLAIM_MS)
        .delay(move || {
            if owner().is_some() {
                ripple_delay(board.last.with(|l| l.as_ref().map(|l| l.to)), pos)
            } else {
                0.0
            }
        })
        // While a wall is being chosen the other squares the piece could reach stay faintly
        // marked, so changing your mind is one tap away.
        .border_color(move || {
            if is_destination() || !(reachable() || target()) {
                clear()
            } else if board.destination().is_some() {
                seat_color(board.me.get()).opacity(0.35)
            } else {
                seat_color(board.me.get())
            }
        })
        .on_press(move || board.press(Tap::Square(pos)))
        .child(when(
            move || trail().is_some() && !is_destination(),
            move || footprint(board, trail),
        ))
        .child(when(
            move || target() && !is_destination(),
            move || {
                text("⚡")
                    .text_size(move || px(board.metrics.get().cell * 0.4))
                    .text_color(move || seat_color(board.me.get()))
            },
        ))
}

/// A small dot in the mover's colour on each square the last move passed through.
fn footprint(
    board: Board,
    trail: impl Fn() -> Option<Player> + Copy + 'static,
) -> impl IntoElement {
    view()
        .size(move || px(board.metrics.get().cell * 0.16))
        .rounded_full()
        .bg(move || trail().map_or_else(clear, |p| seat_color(p).opacity(0.6)))
}

/// Corner radius that draws a piece as its shape: a circle, or a softened square.
fn corner(size: f32, piece: u8) -> f32 {
    match shape(piece) {
        Shape::Circle => size / 2.0,
        Shape::Square => size * 0.18,
    }
}

/// The players across the top, each with their score; on a wide window the table's
/// buttons sit at its end.
fn top_bar(board: Board, snapshot: Memo<Option<Snapshot>>) -> View {
    let controller = board.controller;
    let is_host = move || controller.role.get() == Some(Role::Host);
    let roster = computed(move || {
        snapshot.with(|s| s.as_ref().map(|s| s.roster.clone()).unwrap_or_default())
    });
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .child(view().flex_1().min_w_0().flex_row().gap_2().child(each(
            move || roster.get(),
            |s: &SeatInfo| s.seat,
            move |seat, _| score_row(board, seat, is_host),
        )))
        .child(when(
            move || board.metrics.get().wide,
            move || table_actions(board),
        ))
}

/// Leave, end the table, and once the game is over, start the next one.
fn table_actions(board: Board) -> View {
    let controller = board.controller;
    let is_host = move || controller.role.get() == Some(Role::Host);
    let over = move || {
        board
            .game
            .with(|g| g.as_ref().is_some_and(|g| g.phase() == Phase::Over))
    };
    view()
        .flex_row()
        .justify_center()
        .gap_2()
        .child(when(
            move || over() && is_host(),
            move || {
                button(
                    "New game",
                    true,
                    || true,
                    move || controller.command(Command::Rematch),
                )
            },
        ))
        .child(when(
            move || over() && !board.results.get(),
            move || {
                button(
                    "Show results",
                    false,
                    || true,
                    move || board.results.set(true),
                )
            },
        ))
        .child(button(
            "How to play",
            false,
            || true,
            super::tutorial::opener(),
        ))
        .child(button(
            "Leave",
            false,
            || true,
            move || controller.send(Intent::Leave),
        ))
        .child(when(is_host, move || {
            button(
                "End table",
                false,
                || true,
                move || controller.send(Intent::End),
            )
        }))
}

fn score_row(
    board: Board,
    seat: ReadSignal<SeatInfo>,
    is_host: impl Fn() -> bool + Copy + 'static,
) -> impl IntoElement {
    let player = move || seat.with(|s| s.seat);
    let shown = counted_score(board, player);

    let acting = move || board.game.with(|g| g.as_ref().and_then(Game::actor)) == Some(player());
    let away = move || seat.with(|s| s.occupant == Occupant::Guest && !s.connected);
    let can_autoplay = move || is_host() && away();
    let tag = move || {
        seat.with(|s| match (s.occupant, s.connected, s.autoplay) {
            (Occupant::Ai, ..) => "computer",
            (_, false, true) => "away · computer plays",
            (_, false, false) => "away",
            _ => "",
        })
    };
    let roomy = move || board.metrics.get().wide;
    let name_line = view()
        .flex_row()
        .items_center()
        .gap_1p5()
        .child(
            text(move || seat.with(short_name))
                .min_w_0()
                .flex_shrink(1.0)
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(bone_ink)
                .truncate(),
        )
        .child(when(
            // A phone has room for the name; who is away still shows.
            move || (board.metrics.get().wide || away()) && !tag().is_empty(),
            move || {
                text(tag)
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(bone_ink)
                    .opacity(0.75)
                    .truncate()
            },
        ))
        .child(when(can_autoplay, move || autoplay_toggle(board, seat)));
    let tally = view()
        .flex_row()
        .items_end()
        .gap_2()
        .child(
            text(move || shown.get().to_string())
                .font_family(DISPLAY)
                .text_size(px(28.0))
                .line_height(px(28.0))
                .text_color(bone_ink),
        )
        .child(claim_badge(board, player))
        .child(view().flex_1())
        .child(walls_stat(board, player));
    view()
        .flex_1()
        .min_w_0()
        .max_w(px(220.0))
        .gap_1()
        .px_2()
        .style_when(roomy, |s| s.px_3())
        .py_2()
        .rounded(px(12.0))
        .bg(move || seat_color(player()))
        .border_2()
        // Whoever's turn it is stands up out of the row in a bright outline; the others sit
        // back a little.
        .border_color(move || {
            if acting() {
                bone()
            } else {
                seat_color(player())
            }
        })
        .opacity(move || if acting() { 1.0_f32 } else { 0.78_f32 })
        .translate_y(move || px(if acting() { -3.0_f32 } else { 0.0_f32 }))
        .transition_all()
        .duration(200.0)
        .ease_out()
        .child(name_line)
        .child(tally)
}

/// Walls a player has left, and a ⚡ while their wall breaker is unused.
fn walls_stat(board: Board, player: impl Fn() -> Player + Copy + 'static) -> impl IntoElement {
    let walls_left = move || {
        board
            .game
            .with(|g| g.as_ref().map_or(0, |g| g.walls_left(player())))
    };
    let breaker = move || {
        board
            .game
            .with(|g| g.as_ref().is_some_and(|g| g.has_breaker(player())))
    };
    view()
        .flex_row()
        .items_center()
        .gap_1()
        .label(move || format!("{} walls left", walls_left()))
        .opacity(0.8)
        .child(view().w(px(3.0)).h(px(12.0)).rounded(px(1.5)).bg(bone_ink))
        .child(
            text(move || walls_left().to_string())
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(bone_ink),
        )
        .child(when(breaker, || text("⚡").text_xs()))
}

/// Lets the host hand an away player's seat to the computer, and take it back.
fn autoplay_toggle(board: Board, seat: ReadSignal<SeatInfo>) -> impl IntoElement {
    text(move || {
        if seat.with(|s| s.autoplay) {
            "Hand back"
        } else {
            "Computer plays"
        }
    })
    .text_xs()
    .font_weight(FontWeight::BOLD)
    .text_color(bone_ink)
    .role(AccessibilityRole::Button)
    .on_press(move || {
        let on = !seat.with(|s| s.autoplay);
        let player = seat.with(|s| s.seat);
        board.controller.command(Command::Autoplay(player, on));
    })
}

/// A player's score as shown: it counts up a square at a time after a claim.
fn counted_score(board: Board, player: impl Fn() -> Player + Copy + 'static) -> Signal<u32> {
    let score = move || {
        board.game.with(|g| {
            g.as_ref()
                .and_then(|g| g.scores().get(player().index()).copied())
                .unwrap_or(0)
        })
    };
    let shown = signal(0_u32);
    effect(move || {
        let goal = score();
        spawn(async move {
            while shown.get_untracked() != goal {
                timer(Duration::from_millis(COUNT_MS)).await;
                if untracked(score) != goal {
                    break;
                }
                shown.set(count_toward(shown.get_untracked(), goal));
            }
        });
    });
    shown
}

/// "+N" beside a player's score for the squares a turn won them. It stays up for a moment
/// even if the next player moves at once, so a claim never flashes by unseen.
fn claim_badge(board: Board, player: impl Fn() -> Player + Copy + 'static) -> impl IntoElement {
    let gained = move || {
        board.last.with(|l| {
            l.as_ref()
                .and_then(|l| l.claimed.get(player().index()).copied())
                .unwrap_or(0)
        })
    };
    let shown = signal(0_u32);
    let shows = signal(0_u64);
    // The timer belongs to the badge, not the effect: the next turn re-runs the effect, and
    // that would cancel a timer it owned.
    let owner = Owner::current();
    effect(move || {
        let n = gained();
        if n == 0 {
            return;
        }
        let id = shows.get_untracked() + 1;
        shows.set(id);
        shown.set(n);
        owner.run(|| {
            spawn(async move {
                timer(BADGE_SHOWN).await;
                if shows.get_untracked() == id {
                    shown.set(0);
                }
            })
        });
    });
    when(
        move || shown.get() > 0,
        move || {
            text(move || format!("+{}", shown.get()))
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .px_1p5()
                .rounded_full()
                .bg(backdrop)
                .text_color(bone)
        },
    )
}
