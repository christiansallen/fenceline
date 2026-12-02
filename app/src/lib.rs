#[cfg(target_arch = "wasm32")]
mod entropy;
mod identity;
mod session;
mod text;

use nsh_base::theme;
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

#[native_module("fenceline/app")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// The whole app.
#[component]
pub fn App() -> impl IntoElement {
    let controller = session::Controller::start();
    let content = move || {
        view()
            .flex_1()
            .items_center()
            .justify_center()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            .child(text(move || format!("{:?}", controller.status.get())))
    };
    app_window().id("main").content(content)
}
