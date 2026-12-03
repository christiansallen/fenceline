//! The lobby: the table code to share, and the seats filling up as players arrive. On a
//! wide screen the code stands on the left and the seats sit in a panel on the right.

use std::time::Duration;

use fenceline_net::{Occupant, SeatInfo, Snapshot};
use nsh_core::prelude::*;

use super::model::{ACTIONS_WIDTH, HOME_MAX, WIDE, initials};
use super::notice;
use super::style::{
    DISPLAY, bone, bone_ink, button, danger, groove, ink, muted, panel_border, part, seat_color,
    sheet, square, tile_depth,
};
use crate::session::{Command, Controller, Intent, Role};

pub fn screen(controller: Controller, snapshot: Memo<Option<Snapshot>>) -> impl IntoElement {
    let is_host = move || controller.role.get() == Some(Role::Host);
    let roster = computed(move || {
        snapshot.with(|s| s.as_ref().map(|s| s.roster.clone()).unwrap_or_default())
    });
    let open_seats = computed(move || {
        snapshot.with(|s| {
            s.as_ref()
                .map_or(0, |s| s.capacity.saturating_sub(s.roster.len()))
        })
    });
    let code = move || {
        controller
            .code
            .get()
            .map(|c| c.to_string())
            .unwrap_or_default()
    };

    let actions = when(is_host, move || {
        view()
            .gap_2()
            .child(button(
                "Add a computer player",
                false,
                move || open_seats.get() > 0,
                move || controller.command(Command::AddAi),
            ))
            .child(button(
                "Start game",
                true,
                move || open_seats.get() == 0,
                move || controller.command(Command::Start),
            ))
    })
    .otherwise(|| {
        text("The host starts the game once every seat is taken.")
            .text_sm()
            .text_color(muted)
    });
    let wide = computed(|| window().width.0 >= WIDE);
    let seats = sheet()
        .child(part(
            "Seats",
            view()
                .gap_2()
                .child(each(
                    move || roster.get(),
                    |s: &SeatInfo| s.seat,
                    move |seat, _| member(controller, seat, is_host),
                ))
                .child(dynamic(move || {
                    let open = open_seats.get();
                    view()
                        .gap_2()
                        .children((0..open).map(|_| open_seat().into_element()))
                        .into_element()
                })),
        ))
        .child(groove())
        .child(view().p_4().gap_2().child(actions));
    let panel = view()
        .w_full()
        .gap_3()
        .style_when(wide, |s| s.w(px(ACTIONS_WIDTH)).flex_shrink_0())
        .child(notice(controller))
        .child(seats);
    layout(wide, share(controller, code), panel)
}

/// The code on the left and the seats on the right on a wide screen; stacked on a phone.
fn layout(wide: Memo<bool>, share: View, panel: View) -> impl IntoElement {
    scroll().flex_1().scrollbar(false).child(
        view()
            .w_full()
            .items_center()
            .px_5()
            .py_6()
            .min_h(move || px(if wide.get() { window().height.0 } else { 0.0 }))
            .style_when(wide, |s| s.justify_center().py_12())
            .child(
                view()
                    .w_full()
                    .max_w(px(HOME_MAX))
                    .gap_6()
                    .style_when(wide, |s| s.flex_row().items_center().gap_12())
                    .child(view().flex_1().child(share))
                    .child(panel),
            ),
    )
}

/// What to tell the others: the code, how they use it, and a way to copy it or leave.
fn share(controller: Controller, code: impl Fn() -> String + Copy + 'static) -> View {
    view()
        .gap_4()
        .max_w(px(480.0))
        .child(
            text("Your table")
                .font_family(DISPLAY)
                .text_size(px(44.0))
                .line_height(px(44.0))
                .text_color(bone),
        )
        .child(code_card(code))
        .child(
            text("Other players type this code on their home screen to join.")
                .text_sm()
                .text_color(muted),
        )
        .child(
            view()
                .flex_row()
                .gap_2()
                .child(view().flex_1().child(button(
                    "Copy code",
                    false,
                    || true,
                    move || {
                        let answer = set_clipboard(code());
                        spawn(async move {
                            let _ = answer.await;
                        });
                    },
                )))
                .child(view().flex_1().child(button(
                    "Leave table",
                    false,
                    || true,
                    move || {
                        controller.send(Intent::End);
                    },
                ))),
        )
}

/// The code in six tiles, as it is typed on the home screen.
fn code_card(code: impl Fn() -> String + Copy + 'static) -> impl IntoElement {
    let cell = move |i: usize| {
        view()
            .flex_1()
            .h(px(76.0))
            .rounded(px(10.0))
            .items_center()
            .justify_center()
            .bg(square)
            .shadow(tile_depth())
            .child(
                text(move || code().chars().nth(i).map(String::from).unwrap_or_default())
                    .font_family(DISPLAY)
                    .text_size(px(48.0))
                    .text_color(bone),
            )
            .into_element()
    };
    view()
        .test_id("table-code")
        .label(code)
        .flex_row()
        .gap_2()
        .children((0..6).map(cell).collect::<Vec<_>>())
}

/// A seat still empty: a dashed slot where the next player will appear.
fn open_seat() -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .h(px(48.0))
        .px_3()
        .rounded(px(12.0))
        .border_2()
        .border_dashed()
        .border_color(panel_border)
        .child(text("Open seat").text_sm().text_color(muted))
}

/// A taken seat. It drops into place when the player arrives.
fn member(
    controller: Controller,
    seat: ReadSignal<SeatInfo>,
    is_host: impl Fn() -> bool + Copy + 'static,
) -> impl IntoElement {
    let removable = move || is_host() && seat.with(|s| s.occupant != Occupant::Host);
    let arrived = signal(reduce_motion());
    if !arrived.get_untracked() {
        spawn(async move {
            timer(Duration::from_millis(30)).await;
            arrived.set(true);
        });
    }
    let color = move || seat_color(seat.with(|s| s.seat));
    view()
        .flex_row()
        .items_center()
        .gap_3()
        .h(px(48.0))
        .px_3()
        .rounded(px(12.0))
        .bg(square)
        .shadow(tile_depth())
        .border_2()
        .border_color(move || color().opacity(0.5))
        .opacity(move || if arrived.get() { 1.0_f32 } else { 0.0_f32 })
        .scale(move || if arrived.get() { 1.0_f32 } else { 0.94_f32 })
        .transition_all()
        .duration(320.0)
        .ease_bezier(0.34, 1.56, 0.64, 1.0)
        .child(
            view()
                .size_8()
                .rounded_full()
                .items_center()
                .justify_center()
                .bg(color)
                .child(
                    text(move || seat.with(|s| initials(&s.name)))
                        .text_xs()
                        .font_weight(FontWeight::BLACK)
                        .text_color(bone_ink),
                ),
        )
        .child(
            text(move || seat.with(|s| s.name.clone()))
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::BOLD)
                .text_color(ink)
                .truncate(),
        )
        .child(
            text(move || {
                seat.with(|s| match (s.occupant, s.connected) {
                    (Occupant::Host, _) => "Host",
                    (Occupant::Ai, _) => "Computer",
                    (Occupant::Guest, true) => "Joined",
                    (Occupant::Guest, false) => "Disconnected",
                })
            })
            .text_xs()
            .text_color(move || {
                if seat.with(|s| s.connected) {
                    muted()
                } else {
                    danger()
                }
            }),
        )
        .child(when(removable, move || {
            text("Remove")
                .text_xs()
                .text_color(danger)
                .role(AccessibilityRole::Button)
                .on_press(move || controller.command(Command::Remove(seat.with(|s| s.seat))))
        }))
}
