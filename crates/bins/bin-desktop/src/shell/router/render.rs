//! `Render for Root`, the page props and the View switch of `Root`. An `impl Root` block for the
//! concern, not a real module (`view/` holds the Views themselves).

use super::Root;
use crate::budgets::view::switcher::SwitcherWidgets;
use crate::form::floating_list::ShellOverlay;
use crate::shell::view::dialog_entity::ModuleDialog;
use crate::shell::view::module_page::PageCue;
use lib_budgets::presenter::SwitcherPresenter;
use lib_shell::{NavInput, ToastInput};
use std::rc::Rc;

use gpui_component::scroll::{Scrollbar, ScrollbarShow};

use gpui::{
    Context, ExternalPaths, KeyDownEvent, MouseDownEvent, ScrollHandle, Window, div, prelude::*, px,
};

use crate::{
    documents::{self},
    navigation::explorer::{self as explorer_view},
    navigation::nav::{FocusZone, InputMode},
    shell::view::dialog_entity::DialogHandle,
    shell::view::page_clicks::PageClicks,
    shell::view::rail::{self as rail_view, context::ContextRail, primary::PrimaryRail},
    shell::view::statusline::{self, StatusLine},
    shell::view::topbar::{self, TopBar},
    shell::view::window_size::{WindowSize, WindowSizeExt},
    theme::{color, type_scale},
    view::{active::ShellView, placeholder},
};

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let window_size = WindowSize::of(window);
        // A `b` override lasts only until the window crosses a Breakpoint (ADR-0042); dropped
        // here, so coming back to the Window Size it was set at draws that size's default.
        self.presenter.window_drawn_at(window_size);
        let rail_mode = self.primary_rail(window_size);
        self.place_budgets_switcher(rail_mode, cx);
        let focus = self.nav().focus();
        // The "1d" spec: "The shell behind the palette drops to 30% opacity" -- the "1e" file
        // explorer reuses the same dimming pattern (Implementation note 10). Applied to the top
        // bar and content row only, not the status line -- that same spec separately describes
        // the status line's own COMMAND-mode content (the live query, "esc close command
        // window"), which stays meaningful precisely because it stays legible; only the
        // navigational frame the palette/explorer visually floats over goes dim.
        let palette_or_explorer = self.presenter.palette_open() || self.presenter.explorer_open();
        // A page's open select list floats over none of these (`form::floating_list`).
        let overlay = palette_or_explorer || self.hosted_dialog().is_some();
        if cx.try_global::<ShellOverlay>().map(|shown| shown.0) != Some(overlay) {
            cx.set_global(ShellOverlay(overlay));
        }
        let content_opacity = if palette_or_explorer || self.help_open() {
            0.3
        } else {
            1.0
        };

        // Both closures go through an `Entity` handle rather than `cx.listener`:
        // `on_click`/`on_hover`'s own signatures are `Fn(_, &mut Window, &mut App)`, with no
        // `&mut Root` parameter for `cx.listener` to supply, and the collapsed rail's
        // `on_row_hover` closure additionally needs to close over each row's own `Noun` --
        // `PrimaryRail` curries that in per-row from the single `Rc` given here.
        let entity = cx.entity();
        let on_rail_toggle: topbar::OnRailToggle = {
            let entity = entity.clone();
            Rc::new(move |_event, window, cx| {
                let window_size = WindowSize::of(window);
                entity.update(cx, |shell, cx| shell.handle_toggle_rail(window_size, cx));
            })
        };
        let on_topbar_action: topbar::OnTopBarAction = {
            let entity = entity.clone();
            Rc::new(move |action, _window, cx| {
                entity.update(cx, |shell, cx| shell.handle_topbar_action(action, cx));
            })
        };
        let on_row_hover: rail_view::primary::OnRowHover = {
            let entity = entity.clone();
            Rc::new(move |noun, hovered, _window, cx| {
                entity.update(cx, |shell, cx| shell.handle_rail_hover(noun, hovered, cx));
            })
        };
        let on_row_click: rail_view::primary::OnRowClick = {
            let entity = entity.clone();
            Rc::new(move |noun, _window, cx| {
                entity.update(cx, |shell, cx| shell.handle_rail_click(noun, cx));
            })
        };
        let on_explorer_entry_click: explorer_view::OnEntryClick = {
            let entity = entity.clone();
            Rc::new(move |path, click_count, _window, cx| {
                entity.update(cx, |shell, cx| {
                    shell.handle_explorer_entry_click(path, click_count, cx)
                });
            })
        };
        let on_explorer_breadcrumb_click: explorer_view::OnBreadcrumbClick = {
            let entity = entity.clone();
            Rc::new(move |path, _window, cx| {
                entity.update(cx, |shell, cx| {
                    shell.handle_explorer_breadcrumb_click(path, cx)
                });
            })
        };
        let on_explorer_filter_toggle: explorer_view::OnFilterToggle = {
            let entity = entity.clone();
            Rc::new(move |filter, _window, cx| {
                entity.update(cx, |shell, cx| {
                    shell.handle_explorer_filter_toggle(filter, cx)
                });
            })
        };
        let on_hint: statusline::OnHint = {
            let entity = entity.clone();
            Rc::new(move |action, window, cx| {
                let window_size = WindowSize::of(window);
                entity.update(cx, |shell, cx| {
                    shell.handle_hint_click(action, window_size, cx)
                });
            })
        };
        let on_toast_dismiss: crate::shell::view::toast::OnDismiss = {
            let entity = entity.clone();
            Rc::new(move |index, _window, cx| {
                entity.update(cx, |shell, cx| {
                    shell.presenter.toast(ToastInput::DismissVisible(index));
                    cx.notify();
                });
            })
        };
        let on_toast_hover: crate::shell::view::toast::OnHover = {
            let entity = entity.clone();
            Rc::new(move |hovered, _window, cx| {
                entity.update(cx, |shell, _cx| {
                    shell.presenter.toast(ToastInput::Hover(hovered))
                });
            })
        };
        // Hidden while the history is open, which lists them in full.
        let toast_history_open = self.toast_history_open();
        let palette = self.presenter.palette();
        let toast_layer = if toast_history_open {
            None
        } else {
            crate::shell::view::toast::render(
                self.presenter.toasts(),
                on_toast_dismiss,
                on_toast_hover,
                window.viewport_size().width,
                cx,
            )
        };
        let on_explorer_cancel: explorer_view::OnCancel = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |shell, cx| shell.handle_explorer_cancel(cx));
            })
        };
        let on_explorer_open: explorer_view::OnOpen = {
            let entity = entity.clone();
            Rc::new(move |_window, cx| {
                entity.update(cx, |shell, cx| shell.handle_explorer_open(cx));
            })
        };
        // The palette's input and `:new`'s File name: the mouse's edits to whichever is open.
        let on_shell_text_edits: crate::form::text_box::OnTextEdits = {
            let entity = entity.clone();
            Rc::new(move |edits, window, cx| {
                let window_size = WindowSize::of(window);
                entity.update(cx, |shell, cx| {
                    if shell.shell_text_edits(edits, window_size, cx) {
                        cx.notify();
                    }
                });
            })
        };
        // Built only while the palette is open, which is the only time it is drawn.
        let palette_mouse = palette
            .is_some()
            .then(|| crate::shell::view::palette::PaletteMouse {
                on_row_click: {
                    let entity = entity.clone();
                    Rc::new(move |row, click_count, window, cx| {
                        let window_size = WindowSize::of(window);
                        entity.update(cx, |shell, cx| {
                            shell.handle_palette_row_click(row, click_count, window_size, cx);
                        });
                    })
                },
                on_row_hover: {
                    let entity = entity.clone();
                    Rc::new(move |row, _window, cx| {
                        entity.update(cx, |shell, cx| shell.handle_palette_hover(row, cx));
                    })
                },
                on_wheel: {
                    let entity = entity.clone();
                    Rc::new(move |rows, _window, cx| {
                        entity.update(cx, |shell, cx| shell.handle_palette_wheel(rows, cx));
                    })
                },
            });
        // The rail's badges, as the Shell's Presenter last read them; with no Ledger open it holds
        // none, so the rail has no badges.
        let rail_counts = self.presenter.view_model().rail_counts.unwrap_or_default();
        let clicks = PageClicks::new(cx);

        // The active View's own element and the narrowest it lays out at, the View told whether
        // the View zone has focus and the Window Size it is drawn at before the status line reads
        // its page status. A View with no handle is drawn here (`render_view`).
        let active_view = self.active_view(cx);
        let active_element = self.active_page(cx).map(|page| {
            page.cue(PageCue::Focused(focus == FocusZone::View), cx);
            page.cue(PageCue::Framed(window_size), cx);
            (page.view().into_any_element(), page.layout().min_width)
        });
        let view_status = self.view_status(cx);

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(color::background(cx))
            .text_color(color::foreground(cx))
            .font_family(type_scale::FONT_FAMILY)
            .text_size(type_scale::BODY)
            .track_focus(&self.focus_handle)
            .group(documents::view::drop_overlay::GROUP)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                this.drop_documents(paths.paths(), cx);
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.handle_key_down(event, WindowSize::of(window), cx) {
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .flex_col()
                    .opacity(content_opacity)
                    .child(TopBar::new(
                        on_rail_toggle,
                        on_topbar_action,
                        self.presenter.can_go_back(),
                        self.presenter.can_go_forward(),
                        self.presenter.can_undo(),
                        // The rows are built only while the dropdown is open, not every frame.
                        self.state.undo_menu_open.then(|| topbar::UndoMenu {
                            history: self.presenter.history(),
                            hovered: self.state.undo_hover,
                        }),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_h(px(0.0))
                            .flex()
                            .child(
                                PrimaryRail::new(
                                    self.nav().primary_highlight(),
                                    focus == FocusZone::PrimaryRail,
                                    rail_mode,
                                    self.state.collapsed_rail_tooltip,
                                    on_row_hover,
                                    on_row_click,
                                )
                                .bill_attention(rail_counts.bills_attention)
                                .budget_over(rail_counts.budgets_over)
                                .documents_inbox(rail_counts.documents_inbox)
                                .ledger_open(self.ledger_open()),
                            )
                            .when(
                                self.nav().context_rail_visible(self.ledger_open()),
                                |this| {
                                    this.child(ContextRail::new(
                                        self.nav().noun(),
                                        self.nav().context(),
                                        focus == FocusZone::ContextRail,
                                    ))
                                },
                            )
                            .child(match active_element {
                                None => render_view(
                                    ShellView::of(active_view),
                                    focus == FocusZone::View,
                                    &clicks,
                                    cx,
                                ),
                                Some((element, min_width)) => view_frame(
                                    element,
                                    min_width,
                                    &self.view_x_scroll_handle,
                                    focus == FocusZone::View,
                                    cx.listener(|shell, _: &MouseDownEvent, _window, cx| {
                                        shell.navigate(NavInput::Focus(FocusZone::View), cx);
                                        cx.notify();
                                    }),
                                    cx,
                                ),
                            }),
                    ),
            )
            .child(
                StatusLine::new(
                    self.presenter.view_model(),
                    self.command_echo(palette.as_ref()),
                )
                .ledger(
                    self.ledger_open(),
                    self.ledger_path().map(std::path::Path::to_path_buf),
                )
                .configuration(self.configuration_file.clone())
                .toast_echo(
                    self.presenter
                        .toasts()
                        .echo()
                        .filter(|_| !toast_history_open)
                        .map(|toast| (toast.kind(), toast.text().to_string())),
                )
                .page(view_status.status)
                .mode_label(
                    crate::navigation::active_view::mode_label(active_view)
                        .filter(|_| self.nav().mode() == InputMode::Normal),
                )
                .on_hint(on_hint),
            )
            .children(palette.zip(palette_mouse).map(|(palette, palette_mouse)| {
                crate::shell::view::palette::render(
                    &palette,
                    window.viewport_size().width,
                    on_shell_text_edits.clone(),
                    &palette_mouse,
                    window,
                    cx,
                )
            }))
            .children(self.presenter.explorer().map(|explorer| {
                explorer_view::render(
                    &explorer,
                    &self.state.explorer_scroll,
                    on_explorer_entry_click,
                    on_explorer_breadcrumb_click,
                    on_explorer_filter_toggle,
                    on_explorer_cancel,
                    on_explorer_open,
                    on_shell_text_edits,
                    cx,
                )
            }))
            .child(documents::view::drop_overlay::render(cx))
            .children(self.hosted_dialog().map(DialogHandle::view))
            // Last: above every dialog, the palette and their scrim, never over the status line.
            .children(toast_layer)
    }
}

/// The active noun's own view interior, for a View `Root` still draws: the placeholder Nouns and
/// the no Ledger open content, whose `:open` and `:new` go through `clicks`. The pane is
/// focus-bordered, a property of the `View` zone itself, and does not scroll: neither has content
/// to move through.
fn render_view(
    view: ShellView,
    focused: bool,
    clicks: &PageClicks<Root>,
    cx: &gpui::App,
) -> gpui::AnyElement {
    let content = match view {
        ShellView::Placeholder(noun) => placeholder::render(noun, cx),
        ShellView::NoLedger => crate::shell::view::no_ledger::render(clicks, cx),
    };

    div()
        .id("view")
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .when(focused, |this| {
            this.border_l(px(2.0)).border_color(color::foreground(cx))
        })
        .child(content)
        .into_any_element()
}

/// The focus-bordered frame a View that renders itself sits in (ADR-0037): the View draws its own
/// scrolling page, and the border says whether the View zone has focus, which is `Root`'s. A
/// click anywhere in the View gives the View zone focus (`on_click_focus`), so a View never sets
/// `Root`'s focus itself.
///
/// A View with a `min_width` lays out at least that wide, and scrolls sideways inside the frame,
/// over a horizontal scroll bar along its bottom edge, when the frame is narrower (ADR-0042).
fn view_frame(
    view: gpui::AnyElement,
    min_width: Option<gpui::Pixels>,
    x_scroll_handle: &ScrollHandle,
    focused: bool,
    on_click_focus: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
    cx: &gpui::App,
) -> gpui::AnyElement {
    let frame = div()
        .id("view-frame")
        .on_mouse_down(gpui::MouseButton::Left, on_click_focus)
        .flex_1()
        .min_w(px(0.0))
        .h_full()
        .flex()
        .when(focused, |this| {
            this.border_l(px(2.0)).border_color(color::foreground(cx))
        });
    let Some(min_width) = min_width else {
        return frame.child(view).into_any_element();
    };
    frame
        .relative()
        .child(
            div()
                .id("view-x-scroll")
                .debug_selector(|| "view-x-scroll".to_string())
                .size_full()
                .flex()
                .overflow_x_scroll()
                .track_scroll(x_scroll_handle)
                .child(
                    div()
                        .debug_selector(|| "view-content".to_string())
                        .flex_1()
                        .min_w(min_width)
                        .h_full()
                        .flex()
                        .child(view),
                ),
        )
        .child(
            div()
                .debug_selector(|| "view-x-scrollbar".to_string())
                // Not occluding: the bar draws only while the View overflows, and the strip must
                // not block clicks on the View's own bottom edge the rest of the time.
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .h(px(12.0))
                .child(
                    Scrollbar::horizontal(x_scroll_handle).scrollbar_show(ScrollbarShow::Always),
                ),
        )
        .into_any_element()
}

impl Root {
    /// Anchors an open Switcher under the page title: past the primary rail and the context
    /// rail, inside the page's gutter.
    fn place_budgets_switcher(
        &self,
        rail_mode: crate::navigation::nav::RailMode,
        cx: &mut gpui::App,
    ) {
        let Some(dialog) = self
            .hosted_dialog()
            .and_then(|dialog| dialog.downcast::<ModuleDialog<SwitcherPresenter>>())
        else {
            return;
        };
        let rail = match rail_mode {
            crate::navigation::nav::RailMode::Expanded => rail_view::primary::WIDTH,
            crate::navigation::nav::RailMode::Collapsed => rail_view::primary::COLLAPSED_WIDTH,
        };
        let left = rail + rail_view::context::WIDTH + px(28.0);
        dialog.update(cx, |dialog, _| {
            *dialog.widgets_mut() = SwitcherWidgets { left }
        });
    }
}
