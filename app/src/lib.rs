#[cfg(target_arch = "wasm32")]
mod entropy;

use nsh_base::theme;
use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

#[native_module("fenceline/app")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

/// Binds an iroh endpoint to prove the networking stack runs on this platform.
async fn probe(status: Signal<String>) {
    let text = match iroh::Endpoint::builder(iroh::endpoint::presets::N0)
        .bind()
        .await
    {
        Ok(endpoint) => format!("network ready: {}", endpoint.id().fmt_short()),
        Err(e) => format!("network failed: {e}"),
    };
    status.set(text);
}

/// The whole app.
#[component]
pub fn App() -> impl IntoElement {
    let status = signal(String::from("starting network..."));
    spawn(probe(status));
    let content = move || {
        view()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_4()
            .bg(move || theme().background)
            .text_color(move || theme().foreground)
            .child(text("Fenceline").text_size(px(32.0)))
            .child(text(move || status.get()))
    };
    app_window().id("main").content(content)
}
