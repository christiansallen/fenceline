use fenceline_core::rules::{MAX_PLAYERS, MIN_PLAYERS};
use fenceline_net::RoomCode;
use fenceline_net::protocol::MAX_NAME_LEN;
use nsh_base::input;
use nsh_core::prelude::*;

use super::notice;
use super::style::{button, choice, ink, muted, page, panel_border, section};
use crate::identity;
use crate::session::{Controller, Intent};

#[allow(clippy::cast_possible_truncation)]
const NAME_INPUT_LIMIT: u32 = MAX_NAME_LEN as u32;

pub fn screen(controller: Controller) -> impl IntoElement {
    let name = signal(identity::saved_name());
    let seats = signal(2usize);
    let code = signal(String::new());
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
            .set(Some("Room codes are 6 letters and digits.".into())),
    };

    page(
        view()
            .child(
                text("Fenceline")
                    .text_size(px(34.0))
                    .font_weight(FontWeight::BLACK)
                    .text_color(ink),
            )
            .child(
                text("Move, build a wall, and fence off more of the board than anyone else.")
                    .text_sm()
                    .text_color(muted),
            )
            .child(notice(controller))
            .child(section(
                "Your name",
                field()
                    .test_id("name")
                    .value(move || name.get())
                    .on_change(move |t: &str| name.set(t.to_owned()))
                    .placeholder("First and last name")
                    .max_length(NAME_INPUT_LIMIT),
            ))
            .child(resumable.map(|code| {
                section(
                    "Your table",
                    button(
                        format!("Resume table {code}"),
                        false,
                        || true,
                        move || {
                            controller.send(Intent::Resume);
                        },
                    ),
                )
            }))
            .child(section("New table", new_table(seats, valid_name, host)))
            .child(section("Join a table", join_table(code, valid_name, join))),
    )
}

fn new_table(
    seats: Signal<usize>,
    valid_name: impl Fn() -> bool + Copy + 'static,
    host: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .gap_3()
        .child(
            view()
                .flex_row()
                .items_center()
                .gap_2()
                .child(text("Players").text_sm().text_color(muted))
                .children((MIN_PLAYERS..=MAX_PLAYERS).map(|n| {
                    choice(
                        n.to_string(),
                        format!("{n} players"),
                        move || seats.get() == n,
                        move || seats.set(n),
                    )
                })),
        )
        .child(button("Create table", true, valid_name, host))
}

fn join_table(
    code: Signal<String>,
    valid_name: impl Fn() -> bool + Copy + 'static,
    join: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    view()
        .flex_row()
        .gap_2()
        .items_center()
        .child(
            field()
                .test_id("code")
                .value(move || code.get())
                .on_change(move |t: &str| code.set(t.to_uppercase()))
                .on_submit(move |_: &str| join())
                .placeholder("ABC234")
                .max_length(7)
                .flex_1()
                .font_family("monospace")
                .text_lg(),
        )
        .child(button(
            "Join",
            true,
            move || valid_name() && RoomCode::parse(&code.get()).is_ok(),
            join,
        ))
}

fn field() -> nsh_base::Input {
    input()
        .px_3()
        .py_2()
        .rounded_lg()
        .border_1()
        .border_color(panel_border)
        .text_color(ink)
}
