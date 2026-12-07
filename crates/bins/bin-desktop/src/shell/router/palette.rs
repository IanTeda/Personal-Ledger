//! The command palette's mouse handlers of `Root` (#1723). An `impl Root` block, not the palette:
//! its Presenter is `lib-shell`'s, held by the Shell's, and `shell::view::palette` draws it. Each
//! reaches the Presenter as one input through `input.rs`, as a key does: a click through `send`,
//! a hover or wheel through `offer`, declined when it changes nothing, so a pointer move within a
//! row or a trackpad's sub-row delta commits, drains and redraws nothing.

use gpui::Context;

use super::Root;
use crate::shell::view::window_size::WindowSize;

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
        if crate::input::offer(cx, |_| {
            let changed = self.presenter.palette_hover(row);
            (changed, changed)
        }) {
            cx.notify();
        }
    }

    /// The wheel over the palette's rows, `rows` rows towards the end of the list.
    pub(super) fn handle_palette_wheel(&mut self, rows: f32, cx: &mut Context<'_, Self>) {
        if crate::input::offer(cx, |_| {
            let changed = self.presenter.palette_scroll(rows);
            (changed, changed)
        }) {
            cx.notify();
        }
    }
}
