#[cfg(target_arch = "wasm32")]
mod entropy;
mod identity;
mod session;
mod text;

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
    app_window()
        .id("main")
        .content(move || ui::root(controller))
}
mod ui;
