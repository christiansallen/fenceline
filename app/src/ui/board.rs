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
    Metrics, PAD, Selection, TOP_BAR, Tap, board_metrics, count_toward, ripple_delay, short_name,
    square_origin, status_line, table_width, tap,
};
use super::notice;
use super::style::{
    DISPLAY, backdrop, board_lit, board_shade, bone, button, danger, frame, ink, muted, panel,
    panel_border, piece_shadow, seat_color, seat_light, square, tile_depth, wall, wall_glow,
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
    };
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

fn grid(board: Board) -> impl IntoElement {
    let rows = (0..=SIZE).flat_map(move |r| {
        let walls = wall_row(board, r).into_element();
        let squares = (r < SIZE).then(|| square_row(board, r).into_element());
        std::iter::once(walls).chain(squares)
    });
    let players = board
        .game
        .with_untracked(|g| g.as_ref().map_or(0, Game::players));
    let tokens = (0..players).flat_map(move |p| {
        let player = Player(u8::try_from(p).unwrap_or(0));
        (0..2).map(move |i| token(board, player, i).into_element())
    });
    let side = move || px(board.metrics.get().side());
    view()
        .relative()
        .bg_linear_to_br()
        .gradient_from(board_lit)
        .gradient_to(board_shade)
        .shadow_xl()
        .rounded(move || px(board.metrics.get().gap))
        .children(rows.collect::<Vec<_>>())
        .child(
            // Pieces live in their own layer, one view each for the whole game, so a move
            // can slide; taps fall through to the squares underneath.
            view()
                .absolute()
                .size(side)
                .pointer_events(PointerEvents::None)
                .children(tokens.collect::<Vec<_>>()),
        )
}

/// One piece, slid to its square. While its owner picks a wall it waits, shrunk, at its
/// destination inside the wall picker. It only starts sliding once it has been on the board
/// for a moment, so a newly placed piece pops in where it lands instead of flying in.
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
        .border_color(move || if selected() { ink() } else { clear() })
        // Hidden pieces wait in the corner, shrunk; fade them out too, or their shadow and
        // highlight show as a speck there.
        .opacity(move || if home().is_some() { 1.0_f32 } else { 0.0_f32 })
        .scale(move || match (home(), previewing()) {
            (None, _) => HIDDEN_SCALE,
            (Some(_), Some(_)) => 0.5,
            (Some(_), None) => 1.0,
        })
        .transition_all()
        .duration(POP_MS)
        .ease_bezier(0.34, 1.56, 0.64, 1.0);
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
        .child(inner)
}

/// Posts and horizontal wall slots along the top edge of row `r` (r == SIZE is the bottom).
fn wall_row(board: Board, r: u8) -> impl IntoElement {
    let cells = (0..=SIZE).flat_map(move |c| {
        let post = post(board, r, c).into_element();
        let slot = (c < SIZE).then(|| h_slot(board, r, c).into_element());
        std::iter::once(post).chain(slot)
    });
    view().flex_row().children(cells.collect::<Vec<_>>())
}

/// How long a piece or wall takes to pop in; the curve overshoots a little, then settles.
const POP_MS: f32 = 320.0;
/// How long a piece takes to slide to its new square.
const SLIDE_MS: f32 = 280.0;
/// Small rather than zero: a zero scale is a singular matrix, which browsers cannot
/// interpolate from, so the pop would jump instead of animating.
const HIDDEN_SCALE: f32 = 0.05;
/// How long a claimed square takes to fill with its owner's colour.
const CLAIM_MS: f32 = 450.0;
/// How often a score counts up by one.
const COUNT_MS: u64 = 70;
/// How long "+N" stays beside a score after a claim.
const BADGE_SHOWN: Duration = Duration::from_millis(2500);

fn square_row(board: Board, r: u8) -> impl IntoElement {
    let cells = (0..=SIZE).flat_map(move |c| {
        let slot = v_slot(board, r, c).into_element();
        let cell = (c < SIZE).then(|| square_view(board, Pos { row: r, col: c }).into_element());
        std::iter::once(slot).chain(cell)
    });
    view().flex_row().children(cells.collect::<Vec<_>>())
}

/// The joint where four wall slots meet: the frame on the border, else the colour of a wall
/// that touches it, so a run of one player's walls reads as one fence.
fn post(board: Board, r: u8, c: u8) -> impl IntoElement {
    let border = r == 0 || r == SIZE || c == 0 || c == SIZE;
    let touching = move || {
        let below = Pos::new(r, c.saturating_sub(1)).filter(|_| c > 0);
        let right = Pos::new(r, c).filter(|_| c < SIZE);
        let above = r.checked_sub(1).and_then(|row| Pos::new(row, c));
        let edges = [
            below.map(|p| (p, Dir::North)),
            below.map(|p| (p, Dir::East)),
            right.map(|p| (p, Dir::North)),
            right.map(|p| (p, Dir::West)),
            above.map(|p| (p, Dir::West)),
        ];
        edges
            .into_iter()
            .flatten()
            .find(|&(p, d)| board.walled(p, d))
            .map(|(p, d)| board.wall_owner(p, d))
    };
    view()
        .size(move || px(board.metrics.get().gap))
        .bg(move || {
            if border {
                frame()
            } else {
                match touching() {
                    Some(Some(owner)) => seat_color(owner),
                    Some(None) => wall(),
                    None => clear(),
                }
            }
        })
        .transition_colors()
        .duration(POP_MS)
}

/// The edge above square (r, c); row SIZE is the bottom border.
fn h_slot(board: Board, r: u8, c: u8) -> impl IntoElement {
    let edge = (r > 0 && r < SIZE).then_some((Pos { row: r, col: c }, Dir::North));
    slot(board, edge, true)
}

/// The edge left of square (r, c); column SIZE is the right border.
fn v_slot(board: Board, r: u8, c: u8) -> impl IntoElement {
    let edge = (c > 0 && c < SIZE).then_some((Pos { row: r, col: c }, Dir::West));
    slot(board, edge, false)
}

/// A wall slot: the frame on the border, a wall in its builder's colour, a wall choice, or
/// empty. A new wall grows along its length.
fn slot(board: Board, edge: Option<(Pos, Dir)>, horizontal: bool) -> impl IntoElement {
    let choice = move || edge.and_then(|(pos, dir)| board.wall_choice(pos, dir));
    let built = move || edge.is_some_and(|(pos, dir)| board.walled(pos, dir));
    let newest = move || {
        let (pos, dir) = edge?;
        board.last.with(|l| {
            let l = l.as_ref()?;
            let id = Walls::edge_id(l.to, l.wall?)?;
            (Walls::edge_id(pos, dir) == Some(id)).then_some(l.player)
        })
    };
    let length = move || px(board.metrics.get().cell);
    let thickness = move || px(board.metrics.get().gap);
    let grown = move || {
        if edge.is_none() || built() || choice().is_some() {
            1.0_f32
        } else {
            HIDDEN_SCALE
        }
    };
    let view = view()
        .w(move || if horizontal { length() } else { thickness() })
        .h(move || if horizontal { thickness() } else { length() })
        .rounded(px(2.0))
        .bg(move || match edge {
            None => frame(),
            Some((pos, dir)) if board.is_breaking(pos, dir) => wall().opacity(0.2),
            Some((pos, dir)) if built() => board.wall_owner(pos, dir).map_or_else(wall, seat_color),
            Some(_) if choice().is_some() => seat_color(board.me.get()).opacity(0.45),
            Some(_) => clear(),
        })
        .transition_all()
        .duration(POP_MS)
        .ease_bezier(0.34, 1.56, 0.64, 1.0)
        .on_press(move || {
            if let Some(dir) = choice() {
                board.press(Tap::Wall(dir));
            }
        });
    // Shadows are not reactive, so each seat's glow is its own layer.
    let view = (0..4_u8).fold(view, |view, seat| {
        view.style_when(
            move || newest() == Some(Player(seat)),
            move |s| s.shadow(wall_glow(Player(seat))),
        )
    });
    if horizontal {
        view.scale_x(grown)
    } else {
        view.scale_y(grown)
    }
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
        .rounded(move || px(board.metrics.get().cell * 0.18))
        .border_2()
        .items_center()
        .justify_center()
        .role(AccessibilityRole::Button)
        .label(format!("Row {}, column {}", pos.row + 1, pos.col + 1))
        .bg(move || match owner() {
            Some(owner) => seat_color(owner).opacity(0.4),
            None => square(),
        })
        .shadow(tile_depth())
        .transition_colors()
        .duration(CLAIM_MS)
        .delay(move || {
            if owner().is_some() {
                ripple_delay(board.last.with(|l| l.as_ref().map(|l| l.to)), pos)
            } else {
                0.0
            }
        })
        .border_color(move || {
            if (reachable() || target()) && !is_destination() {
                seat_color(board.me.get())
            } else {
                clear()
            }
        })
        .on_press(move || board.press(Tap::Square(pos)))
        .child(when(is_destination, move || wall_picker(board, pos)))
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

/// Inside the chosen destination: the moving piece in the middle and a bar on each open
/// side; tapping a bar builds that wall.
fn wall_picker(board: Board, pos: Pos) -> impl IntoElement {
    let third = move || px(board.metrics.get().cell / 3.0 - 2.0);
    let bar = move |dir: Dir| {
        let open = move || {
            (!board.walled(pos, dir) || board.is_breaking(pos, dir)) && pos.step(dir).is_some()
        };
        view().size(third).child(when(open, move || {
            view()
                .size_full()
                .rounded(px(3.0))
                .bg(wall)
                .role(AccessibilityRole::Button)
                .label(format!("Wall {dir:?}"))
                .on_press(move || board.press(Tap::Wall(dir)))
        }))
    };
    let blank = move || view().size(third);
    // The moving piece itself waits in the middle, drawn by the piece layer.
    let middle = blank();
    view()
        .child(
            view()
                .flex_row()
                .child(blank())
                .child(bar(Dir::North))
                .child(blank()),
        )
        .child(
            view()
                .flex_row()
                .child(bar(Dir::West))
                .child(middle)
                .child(bar(Dir::East)),
        )
        .child(
            view()
                .flex_row()
                .child(blank())
                .child(bar(Dir::South))
                .child(blank()),
        )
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
            view()
                .size(px(8.0))
                .flex_shrink_0()
                .rounded_full()
                .bg(move || seat_color(player())),
        )
        .child(
            text(move || seat.with(short_name))
                .min_w_0()
                .flex_shrink(1.0)
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(ink)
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
                    .text_color(move || if away() { danger() } else { muted() })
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
                .text_color(bone),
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
        .bg(panel)
        .border_2()
        .border_color(move || {
            if acting() {
                seat_color(player())
            } else {
                panel_border()
            }
        })
        .translate_y(move || px(if acting() { -2.0_f32 } else { 0.0_f32 }))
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
        .child(view().w(px(3.0)).h(px(12.0)).rounded(px(1.5)).bg(wall))
        .child(
            text(move || walls_left().to_string())
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(muted),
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
    .text_color(super::style::accent)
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
                .bg(move || seat_color(player()))
                .text_color(backdrop)
        },
    )
}
