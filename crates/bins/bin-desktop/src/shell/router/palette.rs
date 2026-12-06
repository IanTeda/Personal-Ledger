//! The command palette's mouse handlers of `Root` (#1723). An `impl Root` block, not the palette:
//! its Presenter is `lib-shell`'s, held by the Shell's, and `shell::view::palette` draws it. Each
//! reaches the Presenter as one input through `input.rs`' `send`, as a key does.

use gpui::{Context, ScrollDelta};

use super::Root;
use crate::shell::view::{palette::ROW_HEIGHT, window_size::WindowSize};

impl Root {
    /// A click on the palette's visible row `row`, `click_count` `2` for a double-click, which
    /// the Presenter's `palette_click` reads.
    pub(super) fn handle_palette_row_click(
        &mut self,
        row: usize,
        click_count: usize,
        window_size: WindowSize,
        cx: &mut Context<'_, Self>,
    ) {
        self.send_with_router(window_size, cx, |presenter, router| {
            presenter.palette_click(row, click_count, router)
        });
        cx.notify();
    }

    /// The pointer entering the palette's visible row `row`, or leaving the rows with `None`.
    pub(super) fn handle_palette_hover(&mut self, row: Option<usize>, cx: &mut Context<'_, Self>) {
        if crate::input::send(cx, |_| self.presenter.palette_hover(row)) {
            cx.notify();
        }
    }

    /// The wheel over the palette's rows, handed to the Presenter in rows: a notch is one row, a
    /// trackpad's smooth delta its share of a row's height.
    pub(super) fn handle_palette_wheel(&mut self, delta: ScrollDelta, cx: &mut Context<'_, Self>) {
        // gpui's delta is positive scrolling back towards the top, the Presenter's towards the end.
        let rows = match delta {
            ScrollDelta::Lines(lines) => -notch_rows(lines.y),
            ScrollDelta::Pixels(pixels) => -(pixels.y / ROW_HEIGHT),
        };
        if crate::input::send(cx, |_| self.presenter.palette_scroll(rows)) {
            cx.notify();
        }
    }
}

/// A wheel's line delta as one row a notch, signed as the delta is: the platform reports a notch
/// as several lines, so its size says nothing about the rows.
fn notch_rows(lines: f32) -> f32 {
    if lines > 0.0 {
        1.0
    } else if lines < 0.0 {
        -1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_is_one_row_whatever_its_line_count() {
        assert!((notch_rows(-3.0) - -1.0).abs() < f32::EPSILON);
        assert!((notch_rows(1.0) - 1.0).abs() < f32::EPSILON);
        assert!(notch_rows(0.0).abs() < f32::EPSILON);
    }
}
