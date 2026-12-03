//! The end of a game: the board dims, confetti falls in the players' colours, a fanfare
//! plays, and the results card springs in with who won and every player's squares. The
//! card can be put away to look at the final board, and brought back from the table's
//! buttons.

use std::time::Duration;

use fenceline_core::game::Player;
use fenceline_core::rng::Rng;
use fenceline_net::Snapshot;
use nsh_core::prelude::*;

use super::model::{Finale, Standing, finale};
use super::style::{
    DISPLAY, backdrop, bone, bone_ink, button, ink, muted, panel, panel_border, seat_color,
};
use crate::session::{Command, Controller, Intent, Role};

/// How many pieces of confetti fall, and the longest any takes to fall.
const CONFETTI: usize = 64;
const FALL_MS: f32 = 3600.0;
/// How long the card takes to spring in.
const ENTER_MS: f32 = 480.0;

/// The results over the board once the game is over, while `open`.
pub fn overlay(
    controller: Controller,
    snapshot: Memo<Option<Snapshot>>,
    open: Signal<bool>,
) -> impl IntoElement {
    let result = computed(move || snapshot.with(|s| s.as_ref().and_then(finale)));
    // The fanfare plays when the game ends in front of you, not when a finished game is
    // opened again; a new game puts the card back for its own ending.
    let seen = std::cell::Cell::new(None);
    effect(move || {
        let over = result.with(Option::is_some);
        if over && seen.replace(Some(over)) == Some(false) {
            super::sound::win();
        }
        seen.set(Some(over));
        if !over {
            open.set(true);
        }
    });
    when(
        move || result.with(Option::is_some) && open.get(),
        move || layer(controller, result, open),
    )
}

fn layer(controller: Controller, result: Memo<Option<Finale>>, open: Signal<bool>) -> View {
    let shown = signal(reduce_motion());
    if !shown.get_untracked() {
        spawn(async move {
            timer(Duration::from_millis(30)).await;
            shown.set(true);
        });
    }
    let colors: Vec<Player> = result.with_untracked(|r| {
        r.as_ref()
            .map(|r| r.standings.iter().map(|s| s.player).collect())
            .unwrap_or_default()
    });
    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .items_center()
        .justify_center()
        .p_4()
        .child(
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .right(px(0.0))
                .bottom(px(0.0))
                .bg(backdrop)
                .opacity(move || if shown.get() { 0.78_f32 } else { 0.0_f32 })
                .transition_all()
                .duration(320.0),
        )
        .child(when(|| !reduce_motion(), move || confetti(colors.clone())))
        .child(
            card(controller, result, open)
                .opacity(move || if shown.get() { 1.0_f32 } else { 0.0_f32 })
                .scale(move || if shown.get() { 1.0_f32 } else { 0.82_f32 })
                .translate_y(move || px(if shown.get() { 0.0 } else { 28.0 }))
                .transition_all()
                .duration(ENTER_MS)
                .delay(140.0)
                .ease_bezier(0.34, 1.56, 0.64, 1.0),
        )
}

/// Who won, why the game ended, every player's squares, and what to do next.
fn card(controller: Controller, result: Memo<Option<Finale>>, open: Signal<bool>) -> View {
    let is_host = move || controller.role.get() == Some(Role::Host);
    let headline =
        move || result.with(|r| r.as_ref().map(|r| r.headline.clone()).unwrap_or_default());
    let detail = move || result.with(|r| r.as_ref().map(|r| r.detail.clone()).unwrap_or_default());
    // A sole winner's name shows in their colour; a shared win in the light ink.
    let headline_color = move || {
        result.with(|r| match r.as_ref().map(|r| r.winners.as_slice()) {
            Some([one]) => seat_color(*one),
            _ => bone(),
        })
    };
    let size = move || {
        px(if window().width.0 >= 520.0 {
            76.0
        } else {
            54.0
        })
    };
    let rows =
        result.with_untracked(|r| r.as_ref().map(|r| r.standings.clone()).unwrap_or_default());
    view()
        .w_full()
        .max_w(px(460.0))
        .gap_5()
        .p_6()
        .rounded(px(22.0))
        .bg(panel)
        .border_2()
        .border_color(panel_border)
        .shadow_xl()
        .child(
            view()
                .gap_2()
                .child(
                    text(headline)
                        .font_family(DISPLAY)
                        .text_size(size)
                        .line_height(size)
                        .text_color(headline_color),
                )
                .child(text(detail).text_sm().text_color(muted)),
        )
        .child(
            view().gap_2().children(
                rows.into_iter()
                    .enumerate()
                    .map(|(i, row)| standing(i + 1, row).into_element())
                    .collect::<Vec<_>>(),
            ),
        )
        .child(
            view()
                .gap_2()
                .child(when(is_host, move || {
                    button(
                        "New game",
                        true,
                        || true,
                        move || controller.command(Command::Rematch),
                    )
                }))
                .child(when(
                    move || !is_host(),
                    || {
                        text("The host can start a new game.")
                            .text_sm()
                            .text_color(muted)
                            .text_center()
                    },
                ))
                .child(
                    view()
                        .flex_row()
                        .gap_2()
                        .child(view().flex_1().child(button(
                            "Look at the board",
                            false,
                            || true,
                            move || open.set(false),
                        )))
                        .child(view().flex_1().child(button(
                            "Leave",
                            false,
                            || true,
                            move || controller.send(Intent::Leave),
                        ))),
                ),
        )
}

/// One player's place: the winners on their own colour, everyone else on the card.
fn standing(rank: usize, row: Standing) -> impl IntoElement {
    let winner = row.winner;
    let player = row.player;
    let ink_color = move || if winner { bone_ink() } else { ink() };
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .px_4()
        .py_2()
        .rounded(px(14.0))
        .bg(move || {
            if winner {
                seat_color(player)
            } else {
                backdrop().opacity(0.5)
            }
        })
        .border_2()
        .border_color(move || {
            if winner {
                bone()
            } else {
                seat_color(player).opacity(0.6)
            }
        })
        .child(
            text(rank.to_string())
                .w(px(22.0))
                .font_family(DISPLAY)
                .text_size(px(24.0))
                .text_color(ink_color),
        )
        .child(
            text(row.name)
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::BOLD)
                .text_color(ink_color)
                .truncate(),
        )
        .child(
            text(row.squares.to_string())
                .font_family(DISPLAY)
                .text_size(px(30.0))
                .line_height(px(30.0))
                .text_color(ink_color),
        )
        .child(
            text(if row.squares == 1 {
                "square"
            } else {
                "squares"
            })
            .w(px(56.0))
            .text_xs()
            .text_color(ink_color)
            .opacity(0.8),
        )
}

/// Confetti in the players' colours, falling once from above the window to below it, each
/// piece on its own path, spin and speed.
fn confetti(colors: Vec<Player>) -> impl IntoElement {
    let falling = signal(false);
    spawn(async move {
        timer(Duration::from_millis(40)).await;
        falling.set(true);
    });
    let mut rng = Rng::new(0x00c0_ffee);
    #[allow(clippy::cast_possible_truncation)]
    let mut unit = move || rng.unit() as f32;
    let pieces: Vec<_> = (0..CONFETTI)
        .map(|i| {
            let player = colors[i % colors.len().max(1)];
            let x = unit();
            let drift = (unit() - 0.5) * 160.0;
            let spin = 360.0 + unit() * 900.0;
            let duration = FALL_MS * (0.6 + 0.4 * unit());
            let delay = unit() * 700.0;
            let wide = unit() > 0.5;
            view()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .w(px(if wide { 14.0 } else { 8.0 }))
                .h(px(if wide { 8.0 } else { 14.0 }))
                .rounded(px(2.0))
                .bg(move || seat_color(player))
                .translate_x(move || {
                    px(window().width.0 * x + if falling.get() { drift } else { 0.0 })
                })
                .translate_y(move || {
                    px(if falling.get() {
                        window().height.0 + 40.0
                    } else {
                        -40.0
                    })
                })
                .rotate(move || deg(if falling.get() { spin } else { 0.0 }))
                .transition_transform()
                .duration(duration)
                .delay(delay)
                .ease_bezier(0.3, 0.1, 0.6, 1.0)
                .into_element()
        })
        .collect();
    view()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bottom(px(0.0))
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .children(pieces)
}
