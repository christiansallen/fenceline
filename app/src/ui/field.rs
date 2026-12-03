//! The living field behind the home and lobby screens: a faint board of tiles where small
//! plots are fenced off, filled with a player's colour, and let go again, slowly, as if a
//! quiet game were being played underneath.

use std::time::Duration;

use fenceline_core::game::Player;
use fenceline_core::rng::Rng;
use nsh_core::prelude::*;

use super::model::{HERO_HEIGHT, HOME_MAX, PAD, WIDE, board_metrics, table_width};
use super::style::{fence_tile, seat_color};

/// A tile's side and the gap between tiles, in points.
pub const TILE: f32 = 40.0;
pub const TILE_GAP: f32 = 6.0;
/// How many plots can be on the field at once; each lives for two ticks, then fades for one
/// before its slot is reused.
const SLOTS: usize = 3;
/// Time between one plot being fenced and the next.
const TICK: Duration = Duration::from_millis(1700);
/// How long a tile takes to take on or lose a plot's colour, and how much later each step
/// away from the plot's corner starts.
const FILL_MS: f32 = 900.0;
const STEP_MS: f32 = 70.0;

/// A rectangle of tiles, fenced in one player's colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plot {
    pub row: u16,
    pub col: u16,
    pub rows: u16,
    pub cols: u16,
    pub seat: u8,
}

impl Plot {
    pub fn covers(&self, row: u16, col: u16) -> bool {
        (self.row..self.row + self.rows).contains(&row)
            && (self.col..self.col + self.cols).contains(&col)
    }

    /// Steps from the plot's top-left tile, so its colour spreads out from one corner.
    pub fn steps_to(&self, row: u16, col: u16) -> u16 {
        row.abs_diff(self.row) + col.abs_diff(self.col)
    }
}

/// A rectangle of tiles that plots stay out of, such as the area behind the title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub row: u16,
    pub col: u16,
    pub rows: u16,
    pub cols: u16,
}

impl Area {
    #[cfg(test)]
    pub const NONE: Area = Area {
        row: 0,
        col: 0,
        rows: 0,
        cols: 0,
    };

    fn overlaps(&self, plot: &Plot) -> bool {
        plot.row < self.row + self.rows
            && self.row < plot.row + plot.rows
            && plot.col < self.col + self.cols
            && self.col < plot.col + plot.cols
    }
}

/// Whole tiles in `len` points, for window-sized lengths.
fn tiles_in(len: f32) -> u16 {
    // Window sizes in points are small and positive.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (len / (TILE + TILE_GAP)).max(0.0) as u16;
    n
}

/// Every row of the tile columns under a centred column of content `content` points wide.
fn behind_column(width: f32, height: f32, content: f32) -> Area {
    let content = width.min(content);
    let left = ((width - content) / 2.0).max(0.0);
    let first = tiles_in(left);
    let last = tiles_in(left + content) + 1;
    Area {
        row: 0,
        col: first,
        rows: tiles_in(height) + 2,
        cols: last - first,
    }
}

/// The tiles behind the home and lobby content, which plots leave alone so text stays easy
/// to read: on a wide screen everything over the centred content, on a narrow one the title.
pub fn clear_area(width: f32, height: f32) -> Area {
    let column = behind_column(width, height, HOME_MAX);
    if width >= WIDE {
        column
    } else {
        Area {
            rows: tiles_in(HERO_HEIGHT) + 1,
            ..column
        }
    }
}

/// The tiles behind the players' bar and the board during a game.
pub fn table_clear_area(width: f32, height: f32) -> Area {
    let table = table_width(width, board_metrics(width, height));
    behind_column(width, height, table + 2.0 * PAD)
}

/// How many places a plot tries before it sits this tick out.
const TRIES: usize = 12;

/// A new plot of 2-3 by 2-3 tiles, wholly inside a field of `rows` by `cols` tiles and clear
/// of `clear`; None when it found no room in a few tries.
pub fn next_plot(rng: &mut Rng, rows: u16, cols: u16, clear: Area) -> Option<Plot> {
    let pick = |rng: &mut Rng, n: u16| u16::try_from(rng.below(usize::from(n))).unwrap_or(0);
    let size = |rng: &mut Rng, room: u16| (2 + pick(rng, 2)).min(room.max(1));
    (0..TRIES)
        .map(|_| {
            let plot_rows = size(rng, rows);
            let plot_cols = size(rng, cols);
            Plot {
                row: pick(rng, rows - plot_rows + 1),
                col: pick(rng, cols - plot_cols + 1),
                rows: plot_rows,
                cols: plot_cols,
                seat: u8::try_from(rng.below(4)).unwrap_or(0),
            }
        })
        .find(|plot| !clear.overlaps(plot))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Slot {
    plot: Option<Plot>,
    shown: bool,
}

/// The field, sized to the window, drawn behind everything else and never taking a tap.
/// `clear` names the tiles behind the screen's content, which plots stay out of.
pub fn living_field(clear: fn(f32, f32) -> Area) -> impl IntoElement {
    let grid = computed(|| {
        let size = window();
        let count = |len: f32| {
            let n = (len / (TILE + TILE_GAP)).ceil() + 1.0;
            // A window is never tens of thousands of tiles across.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let n = n.clamp(1.0, 200.0) as u16;
            n
        };
        (count(size.height.0), count(size.width.0))
    });
    let slots = signal([Slot::default(); SLOTS]);
    if !reduce_motion() {
        spawn(async move {
            let mut rng = Rng::new(0x00f3_9c3e);
            let mut tick = 0_usize;
            loop {
                timer(TICK).await;
                let (rows, cols) = grid.get_untracked();
                let size = window();
                let plot = next_plot(&mut rng, rows, cols, clear(size.width.0, size.height.0));
                slots.update(|s| {
                    s[tick % SLOTS] = Slot { plot, shown: true };
                    s[(tick + 1) % SLOTS].shown = false;
                });
                tick += 1;
            }
        });
    }
    view()
        .absolute()
        .size_full()
        .overflow_hidden()
        .pointer_events(PointerEvents::None)
        .child(dynamic(move || {
            let (rows, cols) = grid.get();
            tiles(rows, cols, slots).into_element()
        }))
}

fn tiles(rows: u16, cols: u16, slots: Signal<[Slot; SLOTS]>) -> impl IntoElement {
    let row = move |r: u16| {
        view()
            .flex_row()
            .gap(px(TILE_GAP))
            .children((0..cols).map(move |c| tile(r, c, slots).into_element()))
    };
    view()
        .gap(px(TILE_GAP))
        .children((0..rows).map(move |r| row(r).into_element()))
}

fn tile(row: u16, col: u16, slots: Signal<[Slot; SLOTS]>) -> impl IntoElement {
    let owner = move || {
        slots.with(|s| {
            s.iter()
                .filter(|slot| slot.shown)
                .find_map(|slot| slot.plot.filter(|p| p.covers(row, col)))
        })
    };
    let delay = move || {
        slots.with(|s| {
            s.iter()
                .find_map(|slot| slot.plot.filter(|p| p.covers(row, col)))
                .map_or(0.0, |p| f32::from(p.steps_to(row, col)) * STEP_MS)
        })
    };
    view()
        .size(px(TILE))
        .rounded(px(8.0))
        .bg(move || match owner() {
            Some(plot) => seat_color(Player(plot.seat)).opacity(0.07),
            None => fence_tile(),
        })
        .border_1()
        .border_color(move || match owner() {
            Some(plot) => seat_color(Player(plot.seat)).opacity(0.3),
            None => fence_tile(),
        })
        .transition_colors()
        .duration(FILL_MS)
        .delay(delay)
        .ease_in_out()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plots_are_two_or_three_tiles_a_side_and_stay_on_the_field() {
        let mut rng = Rng::new(5);
        for _ in 0..500 {
            let plot = next_plot(&mut rng, 9, 20, Area::NONE).unwrap();
            assert!((2..=3).contains(&plot.rows) && (2..=3).contains(&plot.cols));
            assert!(plot.row + plot.rows <= 9 && plot.col + plot.cols <= 20);
            assert!(plot.seat < 4);
        }
    }

    #[test]
    fn a_plot_fits_a_field_smaller_than_it_would_like() {
        let mut rng = Rng::new(9);
        for _ in 0..50 {
            let plot = next_plot(&mut rng, 1, 2, Area::NONE).unwrap();
            assert!(plot.row + plot.rows <= 1 && plot.col + plot.cols <= 2);
        }
    }

    #[test]
    fn a_plot_covers_its_tiles_and_counts_steps_from_its_corner() {
        let plot = Plot {
            row: 2,
            col: 3,
            rows: 2,
            cols: 3,
            seat: 0,
        };
        assert!(plot.covers(2, 3) && plot.covers(3, 5));
        assert!(!plot.covers(4, 3) && !plot.covers(2, 6) && !plot.covers(1, 3));
        assert_eq!(plot.steps_to(3, 5), 3);
    }

    #[test]
    fn plots_keep_clear_of_the_area_behind_the_title() {
        let clear = Area {
            row: 0,
            col: 0,
            rows: 5,
            cols: 9,
        };
        let mut rng = Rng::new(3);
        let mut placed = 0;
        for _ in 0..300 {
            if let Some(plot) = next_plot(&mut rng, 18, 9, clear) {
                placed += 1;
                assert!(plot.row >= 5, "{plot:?}");
            }
        }
        assert!(placed > 250, "only {placed} of 300 plots found room");
    }

    #[test]
    fn the_table_keeps_plots_off_the_players_and_the_board() {
        let step = TILE + TILE_GAP;
        let clear = table_clear_area(1440.0, 900.0);
        let table = table_width(1440.0, board_metrics(1440.0, 900.0));
        assert!(f32::from(clear.col) * step <= (1440.0 - table) / 2.0);
        assert!(f32::from(clear.col + clear.cols) * step >= (1440.0 + table) / 2.0);
        assert!(f32::from(clear.rows) * step >= 900.0);
        assert!(clear.col > 0, "a wide window leaves margins for plots");
    }

    #[test]
    fn wide_screens_keep_plots_beside_the_content_and_narrow_ones_off_the_title() {
        let wide = clear_area(1440.0, 900.0);
        let step = TILE + TILE_GAP;
        assert!(f32::from(wide.col) * step <= (1440.0 - HOME_MAX) / 2.0);
        assert!(f32::from(wide.col + wide.cols) * step >= (1440.0 + HOME_MAX) / 2.0);
        assert!(f32::from(wide.rows) * step >= 900.0);
        let narrow = clear_area(390.0, 844.0);
        assert_eq!(narrow.col, 0);
        assert!(f32::from(narrow.rows) * step >= HERO_HEIGHT);
        assert!(f32::from(narrow.rows) * step < 844.0 / 2.0);
    }
}
