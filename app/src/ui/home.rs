//! The home screen. On a wide screen the name, its fence and how to play stand on the left
//! and everything you can do sits in one panel on the right; on a phone they stack, actions
//! first after the name. The panel asks your name once, then switches between starting a
//! table and joining one, so only one task is ever on screen.

use std::time::Duration;

use fenceline_core::game::Player;
use fenceline_core::rules::{MAX_PLAYERS, MIN_PLAYERS};
use fenceline_net::RoomCode;
use fenceline_net::protocol::MAX_NAME_LEN;
use nsh_base::input;
use nsh_core::prelude::*;

use super::model::{ACTIONS_WIDTH, HOME_MAX, WIDE, clean_code};
use super::notice;
use super::style::{
    DISPLAY, board_shade, bone, button, fence_tile, groove, ink, muted, panel_border, part,
    seat_color, sheet, square, tile_depth,
};
use crate::identity;
use crate::session::{Controller, Intent};

#[allow(clippy::cast_possible_truncation)]
const NAME_INPUT_LIMIT: u32 = MAX_NAME_LEN as u32;
/// How long the fence rail takes to run under the name, and when each post drops in.
const RAIL_MS: f32 = 650.0;
const POST_AFTER_MS: f32 = 380.0;
const POST_STEP_MS: f32 = 110.0;

/// Which of the two things you can do with a table the panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Task {
    Start,
    Join,
}

pub fn screen(controller: Controller) -> impl IntoElement {
    let name = signal(identity::saved_name());
    let seats = signal(2usize);
    let code = signal(String::new());
    let task = signal(Task::Start);
    let wide = computed(|| window().width.0 >= WIDE);
    let resumable = match identity::saved_host() {
        Ok(saved) => saved.map(|s| s.code()),
        Err(e) => {
            identity::forget_host();
            controller.notice.set(Some(e.to_string()));
            None
        }
    };
    let valid_name = move || {
        let len = name.with(|n| n.trim().chars().count());
        (1..=MAX_NAME_LEN).contains(&len)
    };
    let remember = move || {
        let trimmed = name.with(|n| n.trim().to_owned());
        if let Err(e) = identity::save_name(&trimmed) {
            controller.notice.set(Some(e.to_string()));
        }
        trimmed
    };
    let host = move || {
        let name = remember();
        controller.send(Intent::Host {
            name,
            seats: seats.get_untracked(),
        });
    };
    let join = move || match RoomCode::parse(&code.get_untracked()) {
        Ok(code) => {
            let name = remember();
            controller.send(Intent::Join { name, code });
        }
        Err(_) => controller
            .notice
            .set(Some("A table code is 6 letters and digits.".into())),
    };

    let resume = resumable.map(|code| resume_card(controller, code));
    let panel = sheet()
        .child(part(
            "Your name",
            field()
                .test_id("name")
                .value(move || name.get())
                .on_change(move |t: &str| name.set(t.to_owned()))
                .placeholder("First and last name")
                .max_length(NAME_INPUT_LIMIT),
        ))
        .child(groove())
        .child(
            view()
                .p_4()
                .gap_4()
                .child(tasks(task))
                .child(dynamic(move || match task.get() {
                    Task::Start => view()
                        .gap_3()
                        .child(hint(
                            "You host the game. Pick how many seats, then share the code.",
                        ))
                        .child(new_table(seats, valid_name, host))
                        .into_element(),
                    Task::Join => view()
                        .gap_3()
                        .child(hint("Type the code from the person hosting."))
                        .child(join_table(code, valid_name, join))
                        .into_element(),
                })),
        );
    let actions = view()
        .w_full()
        .gap_3()
        .style_when(wide, |s| s.w(px(ACTIONS_WIDTH)).flex_shrink_0())
        .child(notice(controller))
        .child(resume)
        .child(panel);
    layout(wide, actions)
}

/// The title and how to play beside the actions on a wide screen; stacked on a phone, with
/// the actions straight after the title and how to play last.
fn layout(wide: Memo<bool>, actions: View) -> impl IntoElement {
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
                    .gap_8()
                    .style_when(wide, |s| s.flex_row().items_start().gap_12())
                    .child(
                        view()
                            .flex_1()
                            .gap_8()
                            .child(brand())
                            .child(when(move || wide.get(), how_to_play)),
                    )
                    .child(actions)
                    .child(when(move || !wide.get(), how_to_play)),
            ),
    )
}

/// The table this browser was hosting, ready to pick up again.
fn resume_card(controller: Controller, code: RoomCode) -> View {
    sheet()
        .p_4()
        .gap_3()
        .border_color(bone().opacity(0.5))
        .child(
            text(format!("Your table {code} is still open."))
                .text_sm()
                .text_color(ink),
        )
        .child(button(
            "Resume table",
            false,
            || true,
            move || {
                controller.send(Intent::Resume);
            },
        ))
}

fn hint(words: &'static str) -> impl IntoElement {
    text(words).text_sm().text_color(muted)
}

/// A two-way switch between starting a table and joining one.
fn tasks(task: Signal<Task>) -> impl IntoElement {
    let option = move |this: Task, label: &'static str| {
        let picked = move || task.get() == this;
        view()
            .flex_1()
            .py_2()
            .items_center()
            .rounded(px(10.0))
            .role(AccessibilityRole::Button)
            .label(label)
            .bg(move || {
                if picked() {
                    panel_border()
                } else {
                    panel_border().opacity(0.0)
                }
            })
            .focus_visible(|s| s.ring(px(2.0)).ring_color(bone()))
            .transition_colors()
            .duration(160.0)
            .on_press(move || task.set(this))
            .child(
                text(label)
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(move || if picked() { ink() } else { muted() }),
            )
    };
    view()
        .flex_row()
        .p_1()
        .gap_1()
        .rounded(px(13.0))
        .bg(board_shade().opacity(0.7))
        .child(option(Task::Start, "Start a table"))
        .child(option(Task::Join, "Join a table"))
}

/// A turn in three lines, each with a small drawing of the thing it names.
fn how_to_play() -> impl IntoElement {
    let step = |glyph: View, words: &'static str| {
        view()
            .flex_row()
            .items_start()
            .gap_3()
            .child(view().w(px(32.0)).flex_shrink_0().child(glyph))
            .child(text(words).flex_1().text_sm().text_color(muted))
            .into_element()
    };
    let pieces = view()
        .w(px(32.0))
        .flex_row()
        .items_center()
        .gap_1()
        .child(
            view()
                .size(px(14.0))
                .rounded_full()
                .bg(move || seat_color(Player(0))),
        )
        .child(
            view()
                .size(px(13.0))
                .rounded(px(3.0))
                .bg(move || seat_color(Player(1))),
        );
    let walled = view()
        .size(px(28.0))
        .rounded(px(6.0))
        .bg(square)
        .shadow(tile_depth())
        .items_end()
        .child(view().w(px(4.0)).h_full().rounded(px(2.0)).bg(bone));
    let claimed = view()
        .size(px(28.0))
        .rounded(px(6.0))
        .border_2()
        .border_color(bone().opacity(0.8))
        .bg(seat_color(Player(1)).opacity(0.35));
    view()
        .gap_3()
        .max_w(px(460.0))
        .child(
            text("How to play")
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(ink),
        )
        .child(step(
            pieces,
            "Move one of your pieces. Your circle steps one square in any direction; your square slides one or two in a straight line.",
        ))
        .child(step(walled, "Build a wall on one side of the square it stopped on."))
        .child(step(
            claimed,
            "Close off a region that holds only your pieces and its squares are yours. Most squares wins.",
        ))
        .child(
            view()
                .flex_row()
                .child(button("Learn the rules step by step", false, || true, super::tutorial::opener())),
        )
}

/// The name in the display face with a fence under it: a rail runs out from the left and a
/// post in each player's colour drops in along it. This is the screen's one moment of
/// motion; with reduced motion the fence is simply there.
fn brand() -> impl IntoElement {
    let built = signal(reduce_motion());
    if !built.get_untracked() {
        spawn(async move {
            timer(Duration::from_millis(60)).await;
            built.set(true);
        });
    }
    let post = move |i: u8| {
        view()
            .w(px(7.0))
            .h(px(18.0))
            .rounded(px(2.0))
            .bg(move || seat_color(Player(i)))
            .origin_bottom()
            .scale_y(move || if built.get() { 1.0_f32 } else { 0.05_f32 })
            .opacity(move || if built.get() { 1.0_f32 } else { 0.0_f32 })
            .transition_all()
            .duration(260.0)
            .delay(POST_AFTER_MS + f32::from(i) * POST_STEP_MS)
            .ease_bezier(0.34, 1.56, 0.64, 1.0)
    };
    let fence = view()
        .relative()
        .w_full()
        .h(px(18.0))
        .justify_center()
        .child(
            view()
                .absolute()
                .w_full()
                .h(px(4.0))
                .rounded(px(2.0))
                .bg(bone)
                .origin_left()
                .scale_x(move || if built.get() { 1.0_f32 } else { 0.05_f32 })
                .transition_transform()
                .duration(RAIL_MS)
                .ease_out(),
        )
        .child(
            view()
                .flex_row()
                .justify_between()
                .children((0..4).map(|i| post(i).into_element())),
        );
    // The lockup shrinks to the name, so the fence under it runs exactly as wide.
    let lockup = view()
        .self_start()
        .gap_2()
        .child(
            text("Fenceline")
                .font_family(DISPLAY)
                .text_size(px(78.0))
                .line_height(px(72.0))
                .letter_spacing(px(1.0))
                .text_color(bone),
        )
        .child(fence);
    view()
        .pt_6()
        .gap_2()
        .child(lockup)
        .child(
            text("A board game of walls and territory for 2 to 4 players, each on their own phone or computer.")
                .pt_2()
                .text_sm()
                .text_color(muted),
        )
}

/// Table sizes as tiles, each showing a dot for every seat in that player's colour.
fn new_table(
    seats: Signal<usize>,
    valid_name: impl Fn() -> bool + Copy + 'static,
    host: impl Fn() + 'static,
) -> impl IntoElement {
    let size = move |n: usize| {
        let picked = move || seats.get() == n;
        let dots = (0..n).map(|i| {
            view()
                .size(px(6.0))
                .rounded_full()
                .bg(move || seat_color(Player(u8::try_from(i).unwrap_or(0))))
                .into_element()
        });
        view()
            .flex_1()
            .py_2()
            .gap_1()
            .items_center()
            .rounded(px(12.0))
            .border_2()
            .bg(fence_tile)
            .shadow(tile_depth())
            .border_color(move || if picked() { bone() } else { panel_border() })
            .role(AccessibilityRole::Button)
            .label(format!("{n} players"))
            .focus_visible(|s| s.ring(px(2.0)).ring_color(bone()).ring_offset(px(2.0)))
            .transition_colors()
            .duration(140.0)
            .on_press(move || seats.set(n))
            .child(
                text(n.to_string())
                    .font_family(DISPLAY)
                    .text_size(px(30.0))
                    .text_color(move || if picked() { bone() } else { muted() }),
            )
            .child(view().flex_row().gap_1().children(dots.collect::<Vec<_>>()))
    };
    view()
        .gap_3()
        .child(
            view()
                .flex_row()
                .gap_2()
                .children((MIN_PLAYERS..=MAX_PLAYERS).map(|n| size(n).into_element())),
        )
        .child(button("Create table", true, valid_name, host))
}

/// Six boxes for the table code. One transparent text field lies over them and takes the
/// typing (and pastes); the boxes show what it holds, with the next one to fill outlined.
fn join_table(
    code: Signal<String>,
    valid_name: impl Fn() -> bool + Copy + 'static,
    join: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    let focused = signal(false);
    let typed = move || code.with(|c| c.chars().count());
    let cell = move |i: usize| {
        let shown = move || {
            code.with(|c| c.chars().nth(i).map(String::from))
                .unwrap_or_default()
        };
        let next = move || focused.get() && typed().min(5) == i;
        view()
            .flex_1()
            .h(px(56.0))
            .rounded(px(10.0))
            .items_center()
            .justify_center()
            .border_2()
            .bg(square)
            .shadow(tile_depth())
            .border_color(move || if next() { bone() } else { square() })
            .transition_colors()
            .duration(140.0)
            .child(
                text(shown)
                    .font_family(DISPLAY)
                    .text_size(px(32.0))
                    .text_color(bone),
            )
            .into_element()
    };
    let boxes = view()
        .relative()
        .flex_row()
        .gap_2()
        .children((0..6).map(cell).collect::<Vec<_>>())
        .child(
            input()
                .test_id("code")
                .label("Table code")
                .absolute()
                .size_full()
                .border(px(0.0))
                .bg(square().opacity(0.0))
                .text_color(square().opacity(0.0))
                .caret(false)
                .auto_correct(false)
                .auto_capitalize(AutoCapitalize::Characters)
                .value(move || code.get())
                .on_change(move |t: &str| code.set(clean_code(t)))
                .on_submit(move |_: &str| join())
                .on_focus(move || focused.set(true))
                .on_blur(move || focused.set(false)),
        );
    view().gap_3().child(boxes).child(button(
        "Join table",
        true,
        move || valid_name() && RoomCode::parse(&code.get()).is_ok(),
        join,
    ))
}

fn field() -> nsh_base::Input {
    input()
        .px_3()
        .py_2p5()
        .rounded(px(10.0))
        .border_2()
        .border_color(panel_border)
        .bg(square)
        .text_color(ink)
}
