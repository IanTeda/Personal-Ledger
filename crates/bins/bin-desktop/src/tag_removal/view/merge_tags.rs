//! The Merge tags Dialog (`docs/ux/desktop-mockups/19-tags/README.md`'s 7e) on the shared
//! `crate::dialog` frame at the handoff's 460px: two selects with a `→` between them (the source
//! keeps its accent border, marking the Tag that goes), the red-bordered irreversible callout with
//! live counts and names, and a primary button whose label follows the target.
//!
//! The Presenter reads the keys: the selects take the arrows and `Space`, `Enter` commits an open
//! list, else merges, and typing goes nowhere, rather than reaching the Shell.
//!
//! The `lib-tag-removal` Presenter's [`DialogView`], hosted in a `ModuleDialog` (ADR-0056). The
//! selects' open lists and highlights are the Presenter's.

use gpui::{AnyElement, App, div, prelude::*, px};
use lib_shell::Hint;
use lib_tag_removal::presenter::{
    MergeField, MergeTagsEvent, MergeTagsPresenter, MergeTagsViewModel,
};
use lib_viper::view::{SelectList, SelectView};

use crate::form::colour_field::error_line;
use crate::form::select_field::SelectField;
use crate::shell::view::dialog_entity::{DialogView, ModuleDialogClicks, framed};
use crate::{dialog, theme::color};

/// The Dialog's width: the handoff's 7e.
const WIDTH: gpui::Pixels = px(460.0);

/// The open Dialog's clicks.
type Clicks = ModuleDialogClicks<MergeTagsPresenter>;

impl DialogView for MergeTagsPresenter {
    type Widgets = ();

    fn kind(_view: &MergeTagsViewModel) -> &'static str {
        "MergeTags"
    }

    fn render(
        view: &MergeTagsViewModel,
        _widgets: &mut (),
        clicks: &Clicks,
        cx: &App,
    ) -> AnyElement {
        render(view, clicks, cx)
    }

    /// The chosen Tags' names and any refusal, between the title and whether it would confirm.
    fn readback(view: &MergeTagsViewModel) -> Vec<(&'static str, String)> {
        framed(&view.frame, readback(view))
    }

    fn hints(view: &MergeTagsViewModel) -> Vec<Hint> {
        view.hints.clone()
    }
}

fn render(view: &MergeTagsViewModel, actions: &Clicks, cx: &App) -> AnyElement {
    // A click on a closed field focuses it and toggles its list, closing the other.
    let select = |id: &'static str,
                  select_view: &SelectView<lib_core::TagId>,
                  list: SelectList,
                  field: MergeField,
                  accent: bool| {
        SelectField::new(
            id,
            select_view,
            list,
            actions.select(move |event| MergeTagsEvent::Select(field, event)),
        )
        .accent(accent)
    };
    let selects = div()
        .flex()
        .items_start()
        .gap(px(10.0))
        .child(select(
            "merge-tags-source",
            &view.source,
            view.source_list,
            MergeField::Source,
            true,
        ))
        .child(
            div()
                .flex_none()
                // Level with the closed fields, below their labels.
                .mt(px(26.0))
                .text_size(px(16.0))
                .text_color(color::faint_text(cx))
                .child("\u{2192}"),
        )
        .child(select(
            "merge-tags-target",
            &view.target,
            view.target_list,
            MergeField::Target,
            false,
        ))
        .into_any_element();
    let mut fields = vec![selects, callout(view, cx)];
    fields.extend(view.refusal.clone().map(|text| error_line(text, cx)));
    let card = div()
        .flex()
        .flex_col()
        .child(dialog::header(view.frame.title.clone(), false, cx))
        .child(dialog::body(fields))
        .child(dialog::action_row(
            [
                dialog::cancel_button("merge-tags-cancel", actions.cancel.clone(), cx)
                    .into_any_element(),
                dialog::confirm_button(
                    "merge-tags-confirm",
                    view.frame.submit.clone(),
                    view.frame.can_confirm,
                    false,
                    actions.confirm.clone(),
                    cx,
                )
                .into_any_element(),
            ],
            cx,
        ));
    dialog::overlay(WIDTH, false, card, cx)
}

/// The irreversible callout: `dialog::info_panel`'s red-bordered style, with the count in bold.
/// Until both Tags are chosen it asks for them instead.
fn callout(view: &MergeTagsViewModel, cx: &App) -> AnyElement {
    let panel = div()
        .p(px(10.0))
        .bg(color::chrome(cx))
        .border_l(px(2.0))
        .border_color(color::accent(cx))
        .text_size(px(11.5))
        .text_color(color::muted(cx));
    if view.choosing {
        return panel
            .child(
                view.callout
                    .iter()
                    .map(|segment| segment.text.as_str())
                    .collect::<String>(),
            )
            .into_any_element();
    }
    panel
        .child(dialog::rich_text(
            view.callout.clone(),
            Some(color::foreground(cx).into()),
        ))
        .into_any_element()
}

/// The names of the Tags chosen, for a test.
fn readback(view: &MergeTagsViewModel) -> Vec<(&'static str, String)> {
    [
        ("source", view.source_name.clone()),
        ("target", view.target_name.clone()),
    ]
    .into_iter()
    .filter_map(|(label, name)| Some((label, name?)))
    .chain([("refusal", view.refusal.clone().unwrap_or_default())])
    .collect()
}
