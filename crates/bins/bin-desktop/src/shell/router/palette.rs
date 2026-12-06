//! The command palette's mouse handlers of `Root` (#1723). An `impl Root` block, not the palette:
//! its Presenter is `lib-shell`'s, held by the Shell's, and `shell::view::palette` draws it. Each
//! reaches the Presenter as one input through `input.rs`' `send`, as a key does.

use gpui::{Context, Pixels, ScrollDelta, px};
use lib_list_cursor::Step;
use lib_viper::keymap::SELECT;

use super::Root;
use crate::shell::view::{palette::ROW_HEIGHT, window_size::WindowSize};

impl Root {
    /// A click on the palette's visible row `row`, `click_count` `2` for a double-click: selects
    /// the row, and a double-click then runs it through the submit key, so it runs exactly what
    /// enter runs and an Unavailable row is refused with the same reason.
    pub(super) fn handle_palette_row_click(
        &mut self,
        row: usize,
        click_count: usize,
        window_size: WindowSize,
        cx: &mut Context<'_, Self>,
    ) {
        self.send_with_router(window_size, cx, |presenter, router| {
            let selected = presenter.palette_select_row(row);
            if click_count < 2 {
                return selected;
            }
            let submit = presenter.dialog_keymap().hint_chord(SELECT).to_owned();
            presenter.palette_key(&submit, router)
        });
        cx.notify();
    }

    /// The pointer entering the palette's visible row `row`, or leaving the rows with `None`.
    pub(super) fn handle_palette_hover(&mut self, row: Option<usize>, cx: &mut Context<'_, Self>) {
        if crate::input::send(cx, |_| self.presenter.palette_hover(row)) {
            cx.notify();
        }
    }

    /// The wheel over the palette's rows: a notch steps the selection one row, and a trackpad's
    /// smooth deltas add up to one step per row height, the rest carried to the next delta.
    pub(super) fn handle_palette_wheel(&mut self, delta: ScrollDelta, cx: &mut Context<'_, Self>) {
        let steps = match delta {
            ScrollDelta::Lines(lines) => notch_steps(lines.y),
            ScrollDelta::Pixels(pixels) => {
                let (steps, rest) = smooth_steps(self.state.palette_wheel, pixels.y);
                self.state.palette_wheel = rest;
                steps
            }
        };
        if steps == 0 {
            return;
        }
        // gpui's delta is positive scrolling back towards the top.
        let step = if steps > 0 { Step::Prev } else { Step::Next };
        let moved = crate::input::send(cx, |_| {
            (0..steps.unsigned_abs())
                .fold(false, |moved, _| self.presenter.palette_step(step) || moved)
        });
        if moved {
            cx.notify();
        }
    }
}

/// A wheel's line delta as one step a notch, signed as the delta is: the platform reports a notch
/// as several lines, so its size says nothing about the rows.
fn notch_steps(lines: f32) -> i32 {
    if lines > 0.0 {
        1
    } else if lines < 0.0 {
        -1
    } else {
        0
    }
}

/// The whole rows `carried` and `delta` add up to, signed, and what is left over; a turn the other
/// way drops what was carried.
fn smooth_steps(carried: Pixels, delta: Pixels) -> (i32, Pixels) {
    let carried = if (carried > px(0.0)) == (delta > px(0.0)) {
        carried
    } else {
        px(0.0)
    };
    let total = carried + delta;
    let rows = (total / ROW_HEIGHT).trunc();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a single scroll event spans a handful of rows, far inside i32"
    )]
    let steps = rows as i32;
    (steps, total - ROW_HEIGHT * rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_is_one_step_whatever_its_line_count() {
        assert_eq!(notch_steps(-3.0), -1);
        assert_eq!(notch_steps(1.0), 1);
        assert_eq!(notch_steps(0.0), 0);
    }

    #[test]
    fn smooth_deltas_add_up_to_a_step_per_row_height() {
        let half = ROW_HEIGHT * -0.5;
        let (steps, rest) = smooth_steps(px(0.0), half);
        assert_eq!(steps, 0);
        let (steps, rest) = smooth_steps(rest, half);
        assert_eq!((steps, rest), (-1, px(0.0)));
        let (steps, _) = smooth_steps(px(0.0), ROW_HEIGHT * 2.5);
        assert_eq!(steps, 2);
    }

    #[test]
    fn a_turn_the_other_way_drops_what_was_carried() {
        let (steps, rest) = smooth_steps(ROW_HEIGHT * 0.9, ROW_HEIGHT * -0.5);
        assert_eq!((steps, rest), (0, ROW_HEIGHT * -0.5));
    }
}
