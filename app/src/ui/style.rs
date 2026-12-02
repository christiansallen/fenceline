//! Colours and small shared pieces of UI.

use fenceline_core::game::Player;
use nsh_core::prelude::*;

pub fn backdrop() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0b1120, 0x0b1120)
}

pub fn board_bg() -> AdaptiveColor {
    AdaptiveColor::rgb(0x111827, 0x111827)
}

pub fn square() -> AdaptiveColor {
    AdaptiveColor::rgb(0x1f2937, 0x1f2937)
}

pub fn wall() -> AdaptiveColor {
    AdaptiveColor::rgb(0xf5f0e1, 0xf5f0e1)
}

pub fn frame() -> AdaptiveColor {
    AdaptiveColor::rgb(0x64748b, 0x64748b)
}

pub fn panel() -> AdaptiveColor {
    AdaptiveColor::rgb(0x151c2c, 0x151c2c)
}

pub fn panel_border() -> AdaptiveColor {
    AdaptiveColor::rgb(0x334155, 0x334155)
}

pub fn ink() -> AdaptiveColor {
    AdaptiveColor::rgb(0xf1f5f9, 0xf1f5f9)
}

pub fn muted() -> AdaptiveColor {
    AdaptiveColor::rgb(0x94a3b8, 0x94a3b8)
}

pub fn accent() -> AdaptiveColor {
    AdaptiveColor::rgb(0x5eead4, 0x5eead4)
}

pub fn accent_ink() -> AdaptiveColor {
    AdaptiveColor::rgb(0x042f2e, 0x042f2e)
}

pub fn danger() -> AdaptiveColor {
    AdaptiveColor::rgb(0xfb7185, 0xfb7185)
}

/// Each seat's colour: teal, coral, violet, gold.
pub fn seat_color(player: Player) -> AdaptiveColor {
    const COLORS: [u32; 4] = [0x2dd4bf, 0xfb7185, 0xa78bfa, 0xfbbf24];
    let rgb = COLORS[player.index() % COLORS.len()];
    AdaptiveColor::rgb(rgb, rgb)
}

/// A pill button; `enabled` greys it out and ignores presses when false.
pub fn button(
    label: impl Into<SharedString>,
    primary: bool,
    enabled: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> View {
    let label: SharedString = label.into();
    view()
        .px_4()
        .py_2()
        .rounded_full()
        .border_2()
        .items_center()
        .justify_center()
        .role(AccessibilityRole::Button)
        .label(label.clone())
        .bg(move || if primary { accent() } else { panel() })
        .border_color(move || if primary { accent() } else { panel_border() })
        .style_when(move || !enabled(), |s| s.opacity(0.4))
        .disabled(move || !enabled())
        .on_press(move || {
            if enabled() {
                on_press();
            }
        })
        .child(
            text(label)
                .font_weight(FontWeight::BOLD)
                .text_sm()
                .text_color(move || if primary { accent_ink() } else { ink() }),
        )
}

/// A titled box.
pub fn section(title: &'static str, body: impl IntoElement) -> View {
    view()
        .gap_2()
        .p_3()
        .rounded_xl()
        .border_1()
        .border_color(panel_border)
        .bg(panel)
        .child(
            text(title)
                .text_xs()
                .uppercase()
                .font_weight(FontWeight::BOLD)
                .text_color(muted),
        )
        .child(body)
}

/// A selectable chip with a fixed border width, so selection never changes its size.
pub fn choice(
    shown: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: impl Fn() -> bool + Copy + 'static,
    on_press: impl Fn() + 'static,
) -> View {
    let label: SharedString = label.into();
    let shown: SharedString = shown.into();
    view()
        .px_3()
        .py_1p5()
        .rounded_full()
        .border_2()
        .role(AccessibilityRole::Button)
        .label(label)
        .border_color(move || if selected() { accent() } else { panel_border() })
        .on_press(on_press)
        .child(
            text(shown)
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(move || if selected() { accent() } else { ink() }),
        )
}

/// A narrow centred column that scrolls only if a tiny screen cannot fit it.
pub fn page(body: View) -> impl IntoElement {
    scroll().flex_1().scrollbar(false).child(
        view()
            .w_full()
            .p_4()
            .items_center()
            .child(body.w_full().max_w(px(420.0)).gap_3()),
    )
}
