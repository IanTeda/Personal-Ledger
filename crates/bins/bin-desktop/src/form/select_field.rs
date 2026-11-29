//! The shared dropdown (the Desktop Accounts map's "select control" decision): a closed field
//! showing the current value and a `▾`, opening a list that **floats** over what lies beneath it
//! (#1530), so opening it never changes the height of its Dialog, page or row. Where the list goes,
//! and the backdrop that closes it on a click outside, are `crate::form::floating_list`'s.
//!
//! [`SelectField`] draws a select from its Presenter's `SelectView` and `SelectList` (ADR-0064):
//! the select itself is the Presenter's, and every click on it is a [`SelectEvent`] sent through
//! one callback. Only the open list's window is View state (ADR-0056, settled in #1532): the
//! element keeps its [`ListWindow`] in gpui's keyed element state, keyed by the select's id, so no
//! caller threads it through its render. A read-only variant shows fixed text and takes no clicks
//! (Institution while Type is Cash).

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};
use gpui_component::Sizable as _;
use lib_viper::select::SelectEvent;
use lib_viper::view::{SelectList, SelectView};

use crate::assets::icon::DesktopIcon;
use crate::form::floating_list::{self, Anchor, FloatingList, Side};
use crate::form::list_window::ListWindow;
use crate::form::viper::chosen_label;
use crate::theme::color;

/// A click on a row of a list that isn't a select (a swatch row, a rule's remove), by index.
pub type OnOptionClick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Every click on a select, as the [`SelectEvent`] its Presenter takes.
pub type OnSelect = Rc<dyn Fn(SelectEvent, &mut Window, &mut App)>;

/// A select's padding and text sizes: the form's, or a table cell's.
#[derive(Clone, Copy)]
struct Metrics {
    field_padding: (gpui::Pixels, gpui::Pixels),
    row_padding: (gpui::Pixels, gpui::Pixels),
    text_size: gpui::Pixels,
    icon_size: gpui::Pixels,
}

const REGULAR: Metrics = Metrics {
    field_padding: (px(8.0), px(10.0)),
    row_padding: (px(6.0), px(10.0)),
    text_size: px(13.0),
    icon_size: px(14.0),
};

/// The table cell's size (`padding: 5px 6px`, 12px text), as the Import step draws it.
const COMPACT: Metrics = Metrics {
    field_padding: (px(5.0), px(6.0)),
    row_padding: (px(4.0), px(6.0)),
    text_size: px(12.0),
    icon_size: px(10.0),
};

/// A select as drawn: its labelled field, and its open list floating at the field over
/// everything else.
#[derive(IntoElement)]
pub struct SelectField {
    id: SharedString,
    /// Drawn above the field; an empty label draws none (a table cell's select).
    label: SharedString,
    /// The text in the field: the chosen option's label, or whatever `shown` replaced it with.
    shown: SharedString,
    /// The labels of the options, collected only while the list is open: only an open list draws
    /// them.
    options: Vec<SharedString>,
    /// The position of the chosen option, which its row is drawn bold at (whatever `shown` says).
    chosen: Option<usize>,
    highlight: Option<usize>,
    focused: bool,
    /// Keeps the accent border on while unfocused.
    accent: bool,
    read_only: Option<SharedString>,
    metrics: Metrics,
    on_select: OnSelect,
}

impl SelectField {
    /// `view` with the list its Presenter holds, every click sent to `on_select`.
    pub fn new<T: PartialEq>(
        id: impl Into<SharedString>,
        view: &SelectView<T>,
        list: SelectList,
        on_select: OnSelect,
    ) -> Self {
        let highlight = list.highlight().filter(|_| !view.options.is_empty());
        Self {
            id: id.into(),
            label: view.label.clone().into(),
            shown: chosen_label(view).unwrap_or_default().into(),
            options: if highlight.is_some() {
                view.options
                    .iter()
                    .map(|choice| choice.label.clone().into())
                    .collect()
            } else {
                Vec::new()
            },
            chosen: view.chosen.as_ref().and_then(|chosen| {
                view.options
                    .iter()
                    .position(|choice| &choice.value == chosen)
            }),
            highlight,
            focused: view.focused,
            accent: false,
            read_only: None,
            metrics: REGULAR,
            on_select,
        }
    }

    /// At a table cell's size, as the Import step draws its selects.
    pub fn compact(mut self) -> Self {
        self.metrics = COMPACT;
        self
    }

    /// The accent border while unfocused: Merge tags' source select marks the Tag that goes, and
    /// an Import row's select while nothing is chosen yet.
    pub fn accent(mut self, accent: bool) -> Self {
        self.accent |= accent;
        self
    }

    /// Draws no label above the field whatever the `view` it was built from says: a table cell's
    /// select, whose column heading is already drawn.
    pub fn unlabelled(mut self) -> Self {
        self.label = SharedString::default();
        self
    }

    /// Read-only, showing `text` in place of the value and taking no clicks; `None` leaves it as
    /// it is.
    pub fn read_only(mut self, text: Option<impl Into<SharedString>>) -> Self {
        if let Some(text) = text {
            self.read_only = Some(text.into());
        }
        self
    }

    /// `text` in the field in place of the chosen label: an Import row's "choose …" before a
    /// choice.
    pub fn shown(mut self, text: impl Into<SharedString>) -> Self {
        self.shown = text.into();
        self
    }

    /// The select as two elements, the field and its open list, for a caller already drawing in
    /// a deferred layer (the Transactions filter popover), which can't defer the list again: it
    /// draws the list after everything the list should cover. The list must come after the field
    /// in the tree, since the field lays out first and hands the list its window.
    pub fn split(self) -> (AnyElement, AnyElement) {
        let shared = Rc::new(Split {
            field: RefCell::new(None),
            list: RefCell::new(None),
        });
        *shared.field.borrow_mut() = Some(self);
        (
            SplitField(shared.clone()).into_any_element(),
            SplitList(shared).into_any_element(),
        )
    }

    fn shows_list(&self, cx: &App) -> bool {
        self.highlight.is_some() && self.read_only.is_none() && !floating_list::lists_hidden(cx)
    }

    /// Whether the option at `index` is drawn bold: the chosen one, unless the highlight is on it.
    fn bolds(&self, index: usize) -> bool {
        Some(index) == self.chosen && Some(index) != self.highlight
    }

    /// The rows the open list shows this frame, following the highlight from the window this
    /// select's element state kept. Called only while the list shows: a closed select's element
    /// state goes unread, so gpui drops it at the frame's end and the next open starts over.
    fn window(&self, window: &mut Window, cx: &mut App) -> Range<usize> {
        let len = self.options.len();
        let highlight = self.highlight;
        let kept = window.use_keyed_state(self.id.clone(), cx, |_, _| ListWindow::default());
        // No notify: the window is read in this same draw, so the change needs no redraw.
        kept.update(cx, |kept, _| {
            kept.follow(highlight, len);
            kept.visible(len)
        })
    }

    /// The labelled field, recording where it lies in `anchor` for the list.
    fn field(&self, anchor: Option<&Anchor>, cx: &App) -> AnyElement {
        let id = self.id.clone();
        let metrics = self.metrics;
        let text = self.read_only.clone().unwrap_or_else(|| self.shown.clone());
        let mut field = div()
            .id(id.clone())
            .debug_selector({
                let id = id.clone();
                move || id.to_string()
            })
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .w_full()
            .py(metrics.field_padding.0)
            .px(metrics.field_padding.1)
            .border_1()
            .border_color(
                if (self.focused || self.accent) && self.read_only.is_none() {
                    color::accent(cx)
                } else {
                    color::border(cx)
                },
            )
            .text_size(metrics.text_size)
            .child(div().min_w(px(0.0)).truncate().child(text))
            .child(
                if self.highlight.is_some() {
                    DesktopIcon::ChevronUp
                } else {
                    DesktopIcon::ChevronDown
                }
                .icon()
                .flex_none()
                .with_size(metrics.icon_size)
                .text_color(color::muted(cx)),
            );
        field = if self.read_only.is_some() {
            field
                .bg(color::chrome(cx))
                .text_color(color::faint_text(cx))
        } else {
            let on_select = self.on_select.clone();
            field
                .bg(color::background(cx))
                .cursor_pointer()
                // The click is the select's alone: a row beneath it doesn't take it too.
                .on_click(move |_event, window, cx| {
                    cx.stop_propagation();
                    on_select(SelectEvent::Toggle, window, cx);
                })
        };

        div()
            .w_full()
            .when(!self.label.is_empty(), |this| {
                this.child(
                    div()
                        .font_weight(gpui::FontWeight::EXTRA_BOLD)
                        .text_size(px(12.0))
                        .mb(px(6.0))
                        .child(self.label.clone()),
                )
            })
            // Unpadded and unbordered, so the bounds it records are the field's own.
            .child(
                div()
                    .relative()
                    .children(anchor.map(Anchor::recorder))
                    .child(field),
            )
            .into_any_element()
    }

    /// The open list floating at `anchor`, showing the rows in `rows`, built for the side it opens
    /// on by [`Self::list`].
    fn floating(self, anchor: Anchor, rows: Range<usize>) -> AnyElement {
        let id = self.id.clone();
        let on_select = self.on_select.clone();
        let on_dismiss: crate::dialog::OnClick =
            Rc::new(move |window, cx| on_select(SelectEvent::Dismiss, window, cx));
        let select = Rc::new(self);
        let build: floating_list::ListBuilder =
            Box::new(move |side, cx| select.list(side, rows.clone(), cx));
        FloatingList::new(id, anchor, build, on_dismiss).into_any_element()
    }

    /// The open list's rows in `rows`, bordered on every side but its field's: the field's own
    /// edge is the seam between them.
    fn list(&self, side: Side, rows: Range<usize>, cx: &App) -> AnyElement {
        let id = &self.id;
        let metrics = self.metrics;
        div()
            .id(SharedString::from(format!("{id}-list")))
            .debug_selector({
                let id = id.clone();
                move || format!("{id}-list")
            })
            .flex()
            .flex_col()
            .bg(color::background(cx))
            .border_x_1()
            .map(|this| match side {
                Side::Below => this.border_b_1(),
                Side::Above => this.border_t_1(),
            })
            .border_color(color::border(cx))
            .children(rows.map(|index| {
                let highlighted = Some(index) == self.highlight;
                let on_select = self.on_select.clone();
                div()
                    .id(SharedString::from(format!("{id}-option-{index}")))
                    .debug_selector({
                        let id = id.clone();
                        move || format!("{id}-option-{index}")
                    })
                    .cursor_pointer()
                    .py(metrics.row_padding.0)
                    .px(metrics.row_padding.1)
                    .text_size(metrics.text_size)
                    .truncate()
                    .when(highlighted, |this| {
                        this.bg(color::selection_background(cx))
                            .text_color(color::selection_text(cx))
                    })
                    .when(self.bolds(index), |this| {
                        this.font_weight(gpui::FontWeight::EXTRA_BOLD)
                    })
                    .on_click(move |_event, window, cx| {
                        on_select(SelectEvent::Choose(index), window, cx);
                    })
                    .child(self.options[index].clone())
            }))
            .into_any_element()
    }
}

impl RenderOnce for SelectField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // Only a floating list reads where its field is, and only an open list reads its window.
        let anchor = self.shows_list(cx).then(Anchor::default);
        let field = self.field(anchor.as_ref(), cx);
        let list = anchor.map(|anchor| {
            let rows = self.window(window, cx);
            (anchor, rows)
        });
        let list = list.map(|(anchor, rows)| self.floating(anchor, rows));
        div()
            .flex_1()
            .min_w(px(0.0))
            .child(field)
            .children(list.map(|list| gpui::deferred(list).with_priority(1)))
    }
}

/// What a [`SelectField::split`]'s two halves share: the select, then, once the field has laid
/// out, where it lies and the rows its list shows.
struct Split {
    field: RefCell<Option<SelectField>>,
    list: RefCell<Option<(SelectField, Anchor, Range<usize>)>>,
}

#[derive(IntoElement)]
struct SplitField(Rc<Split>);

impl RenderOnce for SplitField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Some(select) = self.0.field.borrow_mut().take() else {
            return gpui::Empty.into_any_element();
        };
        let anchor = select.shows_list(cx).then(Anchor::default);
        let field = select.field(anchor.as_ref(), cx);
        if let Some(anchor) = anchor {
            let rows = select.window(window, cx);
            *self.0.list.borrow_mut() = Some((select, anchor, rows));
        }
        field
    }
}

#[derive(IntoElement)]
struct SplitList(Rc<Split>);

impl RenderOnce for SplitList {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        match self.0.list.borrow_mut().take() {
            Some((select, anchor, rows)) => select.floating(anchor, rows),
            None => gpui::Empty.into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lib_viper::select::Select;
    use lib_viper::view::Choice;

    /// Two options sharing the label "Same", the second chosen.
    fn two_same_labels(chosen: Option<usize>) -> SelectView<usize> {
        SelectView {
            label: "Pick".to_string(),
            options: vec![
                Choice {
                    value: 0,
                    label: "Same".to_string(),
                },
                Choice {
                    value: 1,
                    label: "Same".to_string(),
                },
            ],
            chosen,
            focused: false,
        }
    }

    fn on_select() -> OnSelect {
        Rc::new(|_, _, _| {})
    }

    /// `view` drawn with its list closed, or open on `highlight`: a `Select` over its options
    /// opened on the first and stepped down to it, since only a `Select` opens a list.
    fn drawn(view: &SelectView<usize>, highlight: Option<usize>) -> SelectField {
        let mut select = Select::new(view.options.clone(), None);
        if let Some(row) = highlight {
            select.event(SelectEvent::Toggle);
            for _ in 0..row {
                select.input(lib_viper::dialog::DialogInput::SelectNext);
            }
        }
        SelectField::new("pick", view, select.list(), on_select())
    }

    #[test]
    fn only_the_chosen_row_is_bold_even_when_labels_repeat() {
        let select = drawn(&two_same_labels(Some(1)), Some(0));
        assert!(
            !select.bolds(0),
            "the highlighted row is not the chosen one"
        );
        assert!(
            select.bolds(1),
            "the chosen row is bold, not the row with its label"
        );

        let closed_on_first = drawn(&two_same_labels(Some(0)), None);
        assert!(closed_on_first.bolds(0));
        assert!(!closed_on_first.bolds(1));
    }

    #[test]
    fn replacing_the_text_leaves_the_chosen_row_bold() {
        let select = drawn(&two_same_labels(Some(1)), Some(0)).shown("choose one");
        assert_eq!(select.shown.as_ref(), "choose one");
        assert!(select.bolds(1));
        assert!(!select.bolds(0));
    }

    #[test]
    fn nothing_is_bold_without_a_chosen_option() {
        let select = drawn(&two_same_labels(None), Some(0));
        assert!(!select.bolds(0) && !select.bolds(1));
    }

    #[test]
    fn a_closed_select_keeps_no_option_labels() {
        let select = drawn(&two_same_labels(Some(1)), None);
        assert!(select.options.is_empty());
        assert!(select.bolds(1));
    }
}
