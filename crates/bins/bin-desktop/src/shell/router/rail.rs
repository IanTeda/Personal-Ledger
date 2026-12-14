//! The primary rail's click, hover and toggle handlers of `Root`. An `impl Root` block, not the
//! rail itself (`shell::view::rail`).

use gpui::{Context, Timer};

use super::{Root, TOOLTIP_REVEAL_DELAY};
use crate::{navigation::nav::Noun, shell::view::window_size::WindowSize};

impl Root {
    /// The TopBar's own rail-toggle button (`Root::render`'s `on_rail_toggle` closure) --
    /// same action as the `b` key, see [`Self::handle_key_down`].
    pub(super) fn handle_toggle_rail(
        &mut self,
        window_size: WindowSize,
        cx: &mut Context<'_, Self>,
    ) {
        self.toggle_rail(window_size);
        cx.notify();
    }

    /// `b`, the TopBar's toggle and the status line's hint: flips the rail drawn at this Window
    /// Size until the window crosses a Breakpoint. Clears any settled collapsed-rail tooltip, which
    /// is meaningless once the rail that anchors it changes shape.
    pub(super) fn toggle_rail(&mut self, window_size: WindowSize) {
        let start_hidden = self.start_sidebar_minimised();
        self.presenter.toggle_rail(window_size, start_hidden);
        self.state.collapsed_rail_tooltip = None;
    }

    /// A collapsed primary-rail row's raw hover transition (`shell::view::rail::primary::PrimaryRail`'s
    /// `on_row_hover`). Leaving a row clears any settled tooltip immediately; entering one
    /// only reveals its tooltip after [`TOOLTIP_REVEAL_DELAY`], and only if hover hasn't since
    /// moved elsewhere -- `hover_generation` is the guard: a stale timer whose captured
    /// generation no longer matches the current one simply does nothing.
    pub(super) fn handle_rail_hover(
        &mut self,
        noun: Noun,
        hovered: bool,
        cx: &mut Context<'_, Self>,
    ) {
        self.state.hover_generation += 1;
        if !hovered {
            self.state.collapsed_rail_tooltip = None;
            cx.notify();
            return;
        }

        let generation = self.state.hover_generation;
        cx.spawn(async move |this, cx| {
            Timer::after(TOOLTIP_REVEAL_DELAY).await;
            this.update(cx, |shell, cx| {
                if shell.state.hover_generation == generation {
                    shell.state.collapsed_rail_tooltip = Some(noun);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// A primary-rail row's click (`shell::view::rail::primary::PrimaryRail`'s `on_row_click`),
    /// expanded or collapsed alike: the Shell's Presenter's `rail_click`, as one input, a jump as
    /// `g` and the palette make, so rail click, `g`-jump and the palette land in the same state.
    /// With no Ledger open a noun that needs one is refused, and the Shell stays put. Settings'
    /// item while Settings shows re-enters it, which goes home to the Settings index.
    pub(super) fn handle_rail_click(&mut self, noun: Noun, cx: &mut Context<'_, Self>) {
        self.send_with_router(WindowSize::Large, cx, |presenter, router| {
            presenter.rail_click(noun, router);
        });
        cx.notify();
    }
}
