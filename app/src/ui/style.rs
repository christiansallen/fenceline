//! Colours and small shared pieces of UI.

use fenceline_core::game::Player;
use nsh_core::prelude::*;

/// The display face: Big Shoulders ExtraBold (OFL), renamed for this app; its tall,
/// narrow letters stand like fence posts.
pub const DISPLAY: &str = "Fenceline Display";
pub const DISPLAY_FONT: &[u8] = include_bytes!("../../assets/fonts/BigShoulders-ExtraBold.woff2");

/// The palette is Sanzo Wada's three-colour combination 166 (*A Dictionary of Color
/// Combinations*, 1933): Deep Slate Green for the field, Naples Yellow for walls and the
/// main action, Grenadine Pink for attention. Other shades are tints of those three.
///
/// The field at dusk: the page behind everything.
pub fn backdrop() -> AdaptiveColor {
    AdaptiveColor::rgb(0x112f2c, 0x112f2c)
}

/// An empty tile of the living field, a shade lighter than the dusk behind it.
pub fn fence_tile() -> AdaptiveColor {
    AdaptiveColor::rgb(0x13322e, 0x13322e)
}

/// The colour of walls, used for the title and the main action: things you build.
pub fn bone() -> AdaptiveColor {
    AdaptiveColor::rgb(0xfbe6a0, 0xfbe6a0)
}

/// Text on bone.
pub fn bone_ink() -> AdaptiveColor {
    AdaptiveColor::rgb(0x112f2c, 0x112f2c)
}

pub fn square() -> AdaptiveColor {
    AdaptiveColor::rgb(0x1b433e, 0x1b433e)
}

pub fn wall() -> AdaptiveColor {
    AdaptiveColor::rgb(0xfbe6a0, 0xfbe6a0)
}

pub fn frame() -> AdaptiveColor {
    AdaptiveColor::rgb(0x4a7a72, 0x4a7a72)
}

pub fn panel() -> AdaptiveColor {
    AdaptiveColor::rgb(0x15403b, 0x15403b)
}

pub fn panel_border() -> AdaptiveColor {
    AdaptiveColor::rgb(0x2a5a53, 0x2a5a53)
}

pub fn ink() -> AdaptiveColor {
    AdaptiveColor::rgb(0xf4efe0, 0xf4efe0)
}

pub fn muted() -> AdaptiveColor {
    AdaptiveColor::rgb(0x9fbab2, 0x9fbab2)
}

pub fn accent() -> AdaptiveColor {
    AdaptiveColor::rgb(0xf48067, 0xf48067)
}

pub fn danger() -> AdaptiveColor {
    AdaptiveColor::rgb(0xf48067, 0xf48067)
}

/// Each seat's colour, all four from Sanzo Wada's *A Dictionary of Color Combinations*:
/// Venice Green, Grenadine Pink, Grayish Lavender and Olive Ocher.
pub fn seat_color(player: Player) -> AdaptiveColor {
    const COLORS: [u32; 4] = [0x62c6bf, 0xf48067, 0xb5b1d8, 0xd6b43e];
    let rgb = COLORS[player.index() % COLORS.len()];
    AdaptiveColor::rgb(rgb, rgb)
}

/// A paler tint of each seat's colour, for the lit side of a piece.
pub fn seat_light(player: Player) -> AdaptiveColor {
    const COLORS: [u32; 4] = [0xb2e6e2, 0xfabcae, 0xdddbf0, 0xebd889];
    let rgb = COLORS[player.index() % COLORS.len()];
    AdaptiveColor::rgb(rgb, rgb)
}

/// The board's top-left and bottom-right, lit from above.
pub fn board_lit() -> AdaptiveColor {
    AdaptiveColor::rgb(0x194540, 0x194540)
}

pub fn board_shade() -> AdaptiveColor {
    AdaptiveColor::rgb(0x0b2421, 0x0b2421)
}

/// Light catching a square's top edge and shade at its bottom, so it reads as a tile set
/// into the board; claimed squares keep the same depth under their colour.
pub fn tile_depth() -> [BoxShadow; 2] {
    [
        BoxShadow {
            offset_x: px(0.0),
            offset_y: px(1.0),
            blur: px(0.0),
            spread: px(0.0),
            color: rgba(0xffffff14).into(),
            inset: true,
        },
        BoxShadow {
            offset_x: px(0.0),
            offset_y: px(-2.0),
            blur: px(3.0),
            spread: px(0.0),
            color: rgba(0x00000059).into(),
            inset: true,
        },
    ]
}

/// A piece's drop shadow, so it sits on the board instead of being painted on it.
pub fn piece_shadow() -> [BoxShadow; 1] {
    [BoxShadow {
        offset_x: px(0.0),
        offset_y: px(3.0),
        blur: px(6.0),
        spread: px(0.0),
        color: rgba(0x00000080).into(),
        inset: false,
    }]
}

/// The newest wall's glow in its builder's colour.
pub fn wall_glow(player: Player) -> [BoxShadow; 1] {
    const GLOWS: [u32; 4] = [0x62c6bfcc, 0xf48067cc, 0xb5b1d8cc, 0xd6b43ecc];
    [BoxShadow {
        offset_x: px(0.0),
        offset_y: px(0.0),
        blur: px(10.0),
        spread: px(1.0),
        color: rgba(GLOWS[player.index() % GLOWS.len()]).into(),
        inset: false,
    }]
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
        .bg(move || match (primary, enabled()) {
            (true, true) => bone(),
            _ => panel().opacity(0.6),
        })
        .border_color(move || match (primary, enabled()) {
            (true, true) => bone(),
            _ => panel_border(),
        })
        .shadow(if primary { lift().to_vec() } else { Vec::new() })
        .hover(|s| s.translate_y(px(-1.0)))
        .active(|s| s.translate_y(px(1.0)).scale(0.98))
        .focus_visible(|s| s.ring(px(2.0)).ring_color(bone()).ring_offset(px(2.0)))
        .transition_all()
        .duration(140.0)
        .ease_out()
        .style_when(move || !enabled(), |s| s.opacity(0.7))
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
                .text_color(move || match (primary, enabled()) {
                    (true, true) => bone_ink(),
                    (true, false) => muted(),
                    _ => ink(),
                }),
        )
}

/// A soft drop under the main action, so it sits proud of the sheet like a built wall.
fn lift() -> [BoxShadow; 1] {
    [BoxShadow {
        offset_x: px(0.0),
        offset_y: px(3.0),
        blur: px(0.0),
        spread: px(0.0),
        color: rgba(0x0000004d).into(),
        inset: false,
    }]
}

/// The translucent sheet the home and lobby screens sit on, so the field shows through.
pub fn sheet() -> View {
    view()
        .w_full()
        .rounded(px(18.0))
        .border_1()
        .border_color(panel_border().opacity(0.8))
        .bg(panel().opacity(0.82))
        .backdrop_blur(px(6.0))
}

/// A part of the sheet with a plain heading; parts are divided by grooves, like squares.
pub fn part(title: &'static str, body: impl IntoElement) -> View {
    view()
        .gap_3()
        .px_4()
        .py_4()
        .child(
            text(title)
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .text_color(ink),
        )
        .child(body)
}

/// The groove between parts of the sheet.
pub fn groove() -> View {
    view().h(px(2.0)).bg(board_shade().opacity(0.7))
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
