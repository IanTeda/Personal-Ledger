//! The view-scroll reset and re-entry of `Root`. An `impl Root` block for the concern, not the focus model
//! itself (`navigation::nav`): the Shell's Presenter moves focus and the rails, and the root Router
//! the View's part of a movement.

use super::{Root, root_router};

impl Root {
    /// The active View has just become the destination: its scroll goes back to the top
    /// ([`root_router::reset_view_scroll`]).
    pub(super) fn reset_view_scroll(&mut self, cx: &mut gpui::App) {
        let view = self.active_view(cx);
        root_router::reset_view_scroll(
            &self.view_x_scroll_handle,
            view,
            &self.settings,
            self.open.as_ref(),
            cx,
        );
    }

    /// The active View was jumped onto while it already showed: its scroll goes back to the top
    /// and it is re-entered ([`root_router::reenter_view`]), which sends Settings home.
    pub(super) fn reenter_view(&mut self, cx: &mut gpui::App) {
        self.reset_view_scroll(cx);
        let view = self.active_view(cx);
        root_router::reenter_view(view, &self.settings, self.open.as_ref(), cx);
    }
}
