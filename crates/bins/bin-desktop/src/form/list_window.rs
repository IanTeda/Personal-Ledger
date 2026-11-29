//! The rows an open select's list shows: at most [`MAX_VISIBLE_ROWS`], the window following the
//! highlight from where it was last drawn. `gpui`-free, so the window's arithmetic is unit-tested
//! without a window; `crate::form::select_field::SelectField` keeps one in its keyed element
//! state, so no caller threads it through its render.

use std::ops::Range;

/// Most rows an open list shows at once; the highlight scrolls the window past this.
pub const MAX_VISIBLE_ROWS: usize = 6;

/// The top row of an open list's window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ListWindow {
    top: usize,
}

impl ListWindow {
    /// The window as drawn over `len` options with `highlight` the open list's highlighted row:
    /// moved only as far as keeps the highlight in it, or back to the top while the list is
    /// closed, so a list reopens on its chosen row.
    pub fn follow(&mut self, highlight: Option<usize>, len: usize) {
        let Some(highlight) = highlight else {
            self.top = 0;
            return;
        };
        if highlight < self.top {
            self.top = highlight;
        } else if highlight >= self.top + MAX_VISIBLE_ROWS {
            self.top = highlight + 1 - MAX_VISIBLE_ROWS;
        }
        self.top = self.top.min(len.saturating_sub(MAX_VISIBLE_ROWS));
    }

    /// The options to draw of `len`: at most [`MAX_VISIBLE_ROWS`], from the window's top.
    pub fn visible(self, len: usize) -> Range<usize> {
        let start = self.top.min(len.saturating_sub(MAX_VISIBLE_ROWS));
        start..(start + MAX_VISIBLE_ROWS).min(len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(window: &mut ListWindow, highlight: Option<usize>, len: usize) -> Range<usize> {
        window.follow(highlight, len);
        window.visible(len)
    }

    #[test]
    fn the_window_is_capped_and_follows_the_highlight_down_and_up() {
        let mut window = ListWindow::default();
        assert_eq!(drawn(&mut window, Some(0), 10), 0..MAX_VISIBLE_ROWS);
        for highlight in 1..=7 {
            window.follow(Some(highlight), 10);
        }
        assert_eq!(window.visible(10), 2..8);
        for highlight in (1..=6).rev() {
            window.follow(Some(highlight), 10);
        }
        assert_eq!(window.visible(10), 1..7);
    }

    #[test]
    fn opening_on_a_late_value_scrolls_it_into_the_window() {
        let mut window = ListWindow::default();
        assert_eq!(drawn(&mut window, Some(9), 10), 4..10);
    }

    #[test]
    fn a_drawn_list_follows_its_highlight_from_the_kept_window_and_a_closed_one_resets_it() {
        let mut window = ListWindow::default();
        assert_eq!(drawn(&mut window, Some(7), 10), 2..8);
        assert_eq!(drawn(&mut window, Some(3), 10), 2..8, "still in the window");
        assert_eq!(drawn(&mut window, None, 10), 0..MAX_VISIBLE_ROWS);
        assert_eq!(window, ListWindow::default());
    }

    #[test]
    fn a_short_list_shows_every_row() {
        let window = ListWindow::default();
        assert_eq!(window.visible(3), 0..3);
        assert_eq!(window.visible(0), 0..0);
    }

    #[test]
    fn a_shrunk_list_pulls_the_window_back_inside_it() {
        let mut window = ListWindow::default();
        drawn(&mut window, Some(9), 10);
        assert_eq!(drawn(&mut window, Some(2), 4), 0..4);
    }
}
