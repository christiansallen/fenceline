//! How to play, a step at a time: each step names one rule and shows it on a small board
//! that plays the rule out, over and over, until the player moves on. It opens over any
//! screen, from the home screen's how-to-play section or from the table's buttons.

use std::rc::Rc;
use std::time::Duration;

use fenceline_core::board::{Dir, Pos, SIZE, Walls};
use fenceline_core::game::{Game, Phase, Player};
use fenceline_core::rules::{Shape, shape};
use nsh_core::prelude::*;

use super::lessons::{Frame, Lesson, YOU, lessons};
use super::model::{Metrics, edge_center, square_origin};
use super::style::{
    DISPLAY, backdrop, board_frame, bone, bone_ink, button, grid_line, ink, muted, panel,
    panel_border, piece_shadow, seat_color, seat_light, square, wall,
};

/// Whether the rules are showing; provided by the root so any screen can open them.
#[derive(Clone, Copy)]
pub struct Rules(pub Signal<bool>);

/// A handle that opens the rules at the first step, for a button on any screen.
pub fn opener() -> impl Fn() + Copy + 'static {
    let rules = use_context::<Rules>();
    move || {
        if let Some(Rules(shown)) = rules {
            shown.set(true);
        }
    }
}

/// The widest the little board gets, and the room kept around the card.
const BOARD_MAX: f32 = 300.0;
const MARGIN: f32 = 16.0;
const CARD_PAD: f32 = 20.0;
const CARD_MAX: f32 = 480.0;
const MOVE_MS: f32 = 360.0;
const FILL_MS: f32 = 450.0;

pub fn overlay(shown: Signal<bool>) -> impl IntoElement {
    when(move || shown.get(), move || layer(shown))
}

fn layer(shown: Signal<bool>) -> View {
    let all: Rc<Vec<Lesson>> = Rc::new(lessons());
    let count = all.len();
    let step = signal(0_usize);
    let frame = signal(0_usize);
    let current = {
        let all = all.clone();
        computed(move || {
            let lesson = &all[step.get()];
            let last = lesson.frames.len() - 1;
            lesson.frames[frame.get().min(last)].clone()
        })
    };
    // Each frame shows for its lesson's beat; the last one stays a beat longer before the
    // lesson plays again from the start. Changing step starts a new run, so a tick already
    // under way doesn't cut the new step's first frame short.
    let run = signal(0_u64);
    {
        let all = all.clone();
        spawn(async move {
            loop {
                let started = run.get_untracked();
                let lesson = &all[step.get_untracked()];
                timer(Duration::from_millis(lesson.beat_ms)).await;
                if run.get_untracked() == started {
                    let frames = lesson.frames.len();
                    frame.update(|f| *f = (*f + 1) % (frames + 1));
                }
            }
        });
    }
    let go = move |to: usize| {
        run.update(|r| *r += 1);
        step.set(to);
        frame.set(0);
    };
    // Hiding the rules disposes everything made here, this step included, so closing
    // touches nothing but `shown`; the next opening starts from the first step anyway.
    let close = move || shown.set(false);
    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .items_center()
        .justify_center()
        .p(px(MARGIN))
        .child(
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .bg(backdrop().opacity(0.8))
                .role(AccessibilityRole::Button)
                .label("Close how to play")
                .on_press(close),
        )
        .child(card(all, step, current, go, close, count))
}

fn card(
    all: Rc<Vec<Lesson>>,
    step: Signal<usize>,
    current: Memo<Frame>,
    go: impl Fn(usize) + Copy + 'static,
    close: impl Fn() + Copy + 'static,
    count: usize,
) -> impl IntoElement {
    let words = {
        let all = all.clone();
        move |title: bool| {
            let all = all.clone();
            move || {
                let lesson = &all[step.get()];
                if title { lesson.title } else { lesson.body }
            }
        }
    };
    let last = move || step.get() + 1 == count;
    scroll()
        .w_full()
        .max_w(px(CARD_MAX))
        .max_h(move || px(window().height.0 - 2.0 * MARGIN))
        .scrollbar(false)
        .child(
            view()
                .w_full()
                .gap_4()
                .p(px(CARD_PAD))
                .rounded(px(22.0))
                .bg(panel)
                .border_2()
                .border_color(panel_border)
                .shadow_xl()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .child(
                            text(move || format!("How to play · {} of {count}", step.get() + 1))
                                .flex_1()
                                .text_sm()
                                .text_color(muted),
                        )
                        .child(
                            text("Close")
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(ink)
                                .role(AccessibilityRole::Button)
                                .on_press(close),
                        ),
                )
                .child(view().items_center().child(mini_board(current)))
                .child(scores(current))
                .child(
                    view()
                        .gap_2()
                        .min_h(px(150.0))
                        .child(
                            text(words(true))
                                .font_family(DISPLAY)
                                .text_size(px(34.0))
                                .line_height(px(36.0))
                                .text_color(bone),
                        )
                        .child(text(words(false)).text_color(ink).line_height(px(22.0))),
                )
                .child(progress(step, count, go))
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(view().flex_1().child(button(
                            "Back",
                            false,
                            move || step.get() > 0,
                            move || go(step.get_untracked().saturating_sub(1)),
                        )))
                        .child(view().flex_1().child(dynamic(move || {
                            if last() {
                                button("Got it", true, || true, close).into_element()
                            } else {
                                button(
                                    "Next",
                                    true,
                                    || true,
                                    move || {
                                        go(step.get_untracked() + 1);
                                    },
                                )
                                .into_element()
                            }
                        }))),
                ),
        )
}

/// A dot per step; the current one is long, and any can be tapped to jump to it.
fn progress(step: Signal<usize>, count: usize, go: impl Fn(usize) + Copy + 'static) -> View {
    view().flex_row().justify_center().gap_2().children(
        (0..count)
            .map(|i| {
                view()
                    .h(px(8.0))
                    .w(move || px(if step.get() == i { 22.0 } else { 8.0 }))
                    .rounded_full()
                    .bg(move || {
                        if step.get() == i {
                            seat_color(YOU)
                        } else {
                            panel_border()
                        }
                    })
                    .transition_all()
                    .duration(200.0)
                    .role(AccessibilityRole::Button)
                    .label(format!("Step {}", i + 1))
                    .on_press(move || go(i))
                    .into_element()
            })
            .collect::<Vec<_>>(),
    )
}

/// Each player's squares under the board, once a frame is about the score.
fn scores(current: Memo<Frame>) -> impl IntoElement {
    // The row keeps its height while empty, so the card doesn't jump when chips appear.
    view().h(px(36.0)).justify_center().child(dynamic(move || {
        let frame = current.get();
        if !frame.scores {
            return view().into_element();
        }
        let mut seats: Vec<(usize, u32)> = frame.game.scores().into_iter().enumerate().collect();
        // You first, then everyone else in seat order.
        seats.sort_by_key(|&(seat, _)| seat != YOU.index());
        let chips = seats.into_iter().map(|(seat, n)| {
            let player = Player(u8::try_from(seat).unwrap_or(0));
            let who = if player == YOU { "You" } else { "Them" };
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .px_3()
                .py_1()
                .rounded_full()
                .bg(move || seat_color(player))
                .child(
                    text(who)
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(bone_ink),
                )
                .child(
                    text(n.to_string())
                        .font_family(DISPLAY)
                        .text_size(px(22.0))
                        .text_color(bone_ink),
                )
                .into_element()
        });
        view()
            .flex_row()
            .justify_center()
            .gap_2()
            .children(chips.collect::<Vec<_>>())
            .into_element()
    }))
}

/// The board's size for the window: as big as fits the card, up to `BOARD_MAX`.
fn metrics() -> Memo<Metrics> {
    computed(|| {
        let room = window().width.0 - 2.0 * (MARGIN + CARD_PAD);
        let side = room.clamp(180.0, BOARD_MAX);
        let (line, frame) = (2.0, 6.0);
        let cell = (side - 2.0 * frame - f32::from(SIZE - 1) * line) / f32::from(SIZE);
        Metrics {
            cell,
            line,
            frame,
            wide: false,
        }
    })
}

fn mini_board(current: Memo<Frame>) -> impl IntoElement {
    let m = metrics();
    let rows = (0..SIZE).map(move |r| {
        view()
            .flex_row()
            .gap(move || px(m.get().line))
            .children(
                (0..SIZE)
                    .map(move |c| cell(current, m, Pos { row: r, col: c }).into_element())
                    .collect::<Vec<_>>(),
            )
            .into_element()
    });
    let edges = (0..SIZE).flat_map(move |r| {
        (0..SIZE).flat_map(move |c| {
            let pos = Pos { row: r, col: c };
            let north = (r > 0).then(|| edge(current, m, pos, Dir::North).into_element());
            let west = (c > 0).then(|| edge(current, m, pos, Dir::West).into_element());
            north.into_iter().chain(west)
        })
    });
    let layer = move || {
        view()
            .absolute()
            .top(px(0.0))
            .left(px(0.0))
            .size(move || px(m.get().side()))
            .pointer_events(PointerEvents::None)
    };
    let players = computed(move || current.with(|f| f.game.players()));
    view()
        .relative()
        .p(move || px(m.get().frame))
        .rounded(move || px(m.get().frame * 1.5))
        .bg(board_frame)
        .child(
            view()
                .gap(move || px(m.get().line))
                .bg(grid_line)
                .children(rows.collect::<Vec<_>>()),
        )
        .child(layer().children(edges.collect::<Vec<_>>()))
        .child(layer().child(dynamic(move || {
            let tokens = (0..players.get()).flat_map(move |p| {
                let player = Player(u8::try_from(p).unwrap_or(0));
                (0..2).map(move |i| piece(current, m, player, i).into_element())
            });
            view().children(tokens.collect::<Vec<_>>()).into_element()
        })))
}

/// Who has the region `pos` is in to themselves, once every piece is down.
fn owner(game: &Game, pos: Pos) -> Option<Player> {
    if game.phase() == Phase::Placing {
        return None;
    }
    game.regions()
        .into_iter()
        .find(|r| r.squares.contains(&pos))
        .and_then(|r| r.sole_owner())
}

fn motion(ms: f32) -> f32 {
    if reduce_motion() { 0.0 } else { ms }
}

fn cell(current: Memo<Frame>, m: Memo<Metrics>, pos: Pos) -> impl IntoElement {
    let fill = move || current.with(|f| owner(&f.game, pos));
    let dot = move || current.with(|f| f.dots.contains(&pos));
    let bolt = move || current.with(|f| f.bolts.contains(&pos));
    view()
        .size(move || px(m.get().cell))
        .items_center()
        .justify_center()
        .bg(move || match fill() {
            Some(p) => seat_color(p).opacity(0.4),
            None => square(),
        })
        .transition_colors()
        .duration(motion(FILL_MS))
        .child(
            view()
                .size(move || px(m.get().cell * 0.24))
                .rounded_full()
                .bg(move || seat_color(YOU))
                .opacity(move || if dot() { 0.9_f32 } else { 0.0_f32 })
                .scale(move || if dot() { 1.0_f32 } else { 0.3_f32 })
                .transition_all()
                .duration(motion(220.0)),
        )
        .child(when(bolt, move || {
            text("⚡")
                .absolute()
                .text_size(move || px(m.get().cell * 0.45))
                .text_color(move || seat_color(YOU))
        }))
}

fn edge(current: Memo<Frame>, m: Memo<Metrics>, pos: Pos, dir: Dir) -> impl IntoElement {
    let horizontal = matches!(dir, Dir::North | Dir::South);
    let id = Walls::edge_id(pos, dir);
    let built = move || current.with(|f| !f.game.walls().is_open(pos, dir));
    let offered =
        move || current.with(|f| f.options.iter().any(|&(p, d)| Walls::edge_id(p, d) == id));
    let shown = move || built() || offered();
    let color = move || {
        current.with(|f| match (built(), f.game.wall_owner(pos, dir)) {
            (true, Some(p)) => seat_color(p),
            (true, None) => wall(),
            (false, _) => bone().opacity(0.5),
        })
    };
    let bar = move || {
        let m = m.get();
        let long = m.cell + 2.0 * m.line;
        let thick = (m.cell * 0.13).clamp(4.0, 7.0).round();
        let (w, h) = if horizontal {
            (long, thick)
        } else {
            (thick, long)
        };
        let (cx, cy) = edge_center(m, pos, dir);
        (w, h, cx - w / 2.0, cy - h / 2.0)
    };
    let grown = move || if shown() { 1.0_f32 } else { 0.05_f32 };
    let line = view()
        .absolute()
        .w(move || px(bar().0))
        .h(move || px(bar().1))
        .translate_x(move || px(bar().2))
        .translate_y(move || px(bar().3))
        .rounded_full()
        .bg(color)
        .opacity(move || if shown() { 1.0_f32 } else { 0.0_f32 })
        .transition_all()
        .duration(motion(320.0))
        .ease_bezier(0.34, 1.56, 0.64, 1.0);
    if horizontal {
        line.scale_x(grown)
    } else {
        line.scale_y(grown)
    }
}

fn piece(current: Memo<Frame>, m: Memo<Metrics>, player: Player, index: u8) -> impl IntoElement {
    let at = move || current.with(|f| f.game.pieces(player).get(usize::from(index)).copied());
    let offset = move |horizontal: bool| {
        let (x, y) = at().map_or((0.0, 0.0), |pos| square_origin(m.get(), pos));
        px(if horizontal { x } else { y })
    };
    let size = move || m.get().cell * 0.62;
    let corner = move || match shape(index) {
        Shape::Circle => size() / 2.0,
        Shape::Square => size() * 0.18,
    };
    view()
        .absolute()
        .size(move || px(m.get().cell))
        .items_center()
        .justify_center()
        .translate_x(move || offset(true))
        .translate_y(move || offset(false))
        .transition_transform()
        .duration(move || if at().is_some() { motion(MOVE_MS) } else { 0.0 })
        .ease_in_out()
        .child(
            view()
                .size(move || px(size()))
                .rounded(move || px(corner()))
                .bg_linear_to_br()
                .gradient_from(move || seat_light(player))
                .gradient_to(move || seat_color(player))
                .shadow(piece_shadow())
                .opacity(move || if at().is_some() { 1.0_f32 } else { 0.0_f32 })
                .scale(move || if at().is_some() { 1.0_f32 } else { 0.05_f32 })
                .transition_all()
                .duration(motion(320.0))
                .ease_bezier(0.34, 1.56, 0.64, 1.0),
        )
}
