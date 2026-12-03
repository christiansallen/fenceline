mod board;
mod field;
mod finale;
mod home;
mod lessons;
mod lobby;
mod model;
mod sound;
mod style;
mod tutorial;

use fenceline_net::Stage;
use nsh_core::prelude::*;

use crate::session::{Controller, Intent, Status};
use style::{backdrop, button, danger, ink, muted, panel};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Home,
    Waiting,
    Lobby,
    Board,
}

pub fn root(controller: Controller) -> impl IntoElement {
    let snapshot = computed(move || controller.snapshot.get());
    let screen = computed(move || {
        if !controller.in_room() {
            return Screen::Home;
        }
        snapshot.with(|s| match s.as_ref().map(|s| &s.stage) {
            None => Screen::Waiting,
            Some(Stage::Lobby) => Screen::Lobby,
            Some(Stage::Playing { .. }) => Screen::Board,
        })
    });
    // The field starts over only when a game starts or ends, not between home and lobby.
    let on_board = computed(move || screen.get() == Screen::Board);
    // The display face ships inside the app; text set in it falls back to the system face
    // for the moment before it loads.
    let rules = signal(false);
    provide_context(tutorial::Rules(rules));
    sound::load();
    let font = register_font(style::DISPLAY_FONT);
    spawn(async move {
        let _ = font.await;
    });
    view()
        .flex_1()
        .relative()
        .bg(backdrop)
        .text_color(ink)
        .child(dynamic(move || {
            let clear = if on_board.get() {
                field::table_clear_area
            } else {
                field::clear_area
            };
            field::living_field(clear).into_element()
        }))
        .child(dynamic(move || match screen.get() {
            Screen::Home => home::screen(controller).into_element(),
            Screen::Waiting => waiting(controller).into_element(),
            Screen::Lobby => lobby::screen(controller, snapshot).into_element(),
            Screen::Board => board::screen(controller, snapshot).into_element(),
        }))
        .child(tutorial::overlay(rules))
}

fn waiting(controller: Controller) -> impl IntoElement {
    let message =
        move || status(&controller.status.get()).unwrap_or_else(|| "Connecting...".into());
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_4()
        .p_6()
        .child(text(message).text_center().text_color(muted))
        .child(button(
            "Leave",
            false,
            || true,
            move || controller.send(Intent::End),
        ))
}

/// Words for the link state; None when there is nothing to say.
fn status(status: &Status) -> Option<String> {
    match status {
        Status::Idle | Status::Online => None,
        Status::Connecting => Some("Connecting...".into()),
        Status::HostAway { attempt } => Some(format!(
            "The host is away. The game is paused until they return (retry {attempt})."
        )),
        Status::Refused(r) => Some(crate::text::refusal(*r).into()),
        Status::Closed => Some("The host ended this table.".into()),
        Status::Failed(message) => Some(message.clone()),
    }
}

/// Errors and link problems, with a dismiss button for errors.
pub fn notice(controller: Controller) -> impl IntoElement {
    let message = move || {
        controller
            .notice
            .get()
            .or_else(|| status(&controller.status.get()))
    };
    when(
        move || message().is_some(),
        move || {
            view()
                .flex_row()
                .gap_2()
                .items_center()
                .p_3()
                .rounded_lg()
                .border_1()
                .border_color(danger)
                .bg(panel)
                .child(
                    text(move || message().unwrap_or_default())
                        .flex_1()
                        .text_sm()
                        .text_color(danger),
                )
                .child(when(
                    move || controller.notice.with(Option::is_some),
                    move || {
                        text("Dismiss")
                            .text_xs()
                            .text_color(muted)
                            .role(AccessibilityRole::Button)
                            .on_press(move || controller.notice.set(None))
                    },
                ))
        },
    )
}
