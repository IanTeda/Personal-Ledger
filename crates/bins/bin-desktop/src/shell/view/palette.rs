//! The floating command palette (`docs/ux/desktop-mockups/01-shell/README.md`'s "1d" spec, the
//! Shell's `:`/`InputMode::Command` state), drawn from `lib-shell`'s palette Presenter's view model
//! (`lib_shell::palette`), which holds the input, matching, selection and history (#1063). What is
//! left here is gpui's: the layout and the row list's scroll handle, which `Root` keeps on the
//! selected row.

use gpui::{App, BoxShadow, Pixels, Window, div, point, prelude::*, px};
use lib_shell::{PaletteEntryRow, PaletteKeys, PaletteRow, PaletteViewModel, fit_name_column};
use lib_viper::view::TextFieldView;

use crate::form::text_box::{OnTextEdits, editable};
use crate::shell::view::text_fit::text_width;
use crate::theme::type_scale;
use crate::{shell::view::window_size, theme::color};

/// Fixed width. Narrower than the "1d" spec's own `820px` -- another deliberate override (see
/// `crate::navigation::command`'s own module doc for the domain-grouping one): now that the binding sits
/// right next to the name instead of pushed to the row's far edge, 820px left the description
/// column far wider than the registry's own longest description ever needs, sized instead to
/// comfortably fit that longest description ("the tags every transaction can carry any number
/// of", 50 characters) plus the name/binding columns before it.
pub const WIDTH: Pixels = px(640.0);

/// Distance from the window's top edge: the "1d" spec's own `top: 96px`.
pub const TOP_OFFSET: Pixels = px(96.0);

/// The row's side padding, each side, and the gap between its columns.
const ROW_PADDING: Pixels = px(16.0);
const COLUMN_GAP: Pixels = px(12.0);

/// The panel's border, each side.
const BORDER: Pixels = px(2.0);

/// Room for the matched part of a name, drawn extra-bold, beyond the signature measured regular.
const BOLD_SLACK: Pixels = px(4.0);

/// The ellipsis a cut signature ends in.
const ELLIPSIS: &str = "\u{2026}";

/// Width of the `<binding>` column, immediately after the name column.
const BINDING_COLUMN_WIDTH: Pixels = px(64.0);

/// Caps the row list at roughly the height the registry's 14 commands took up before domain
/// headers existed (issue #144's domain-grouping change) -- rendering every header on top of
/// every command made the resting-state list noticeably taller than before, so it scrolls past
/// this instead of growing further. Mirrors `crate::navigation::explorer::MAX_ROWS_HEIGHT`'s own reasoning.
const MAX_ROWS_HEIGHT: Pixels = px(448.0);

/// The floating overlay: `position: absolute`, centred at [`TOP_OFFSET`] from the window's top
/// edge (the "1d" spec's `left: 50%; transform: translateX(-50%)`, achieved here with a full-width
/// absolute row that centres its one child, since `gpui` has no transform to recentre).
/// `scroll_handle` is the row list's, which `Root` keeps on the selected row; `on_edits` takes the
/// mouse's edits to the input (`form::text_box`).
pub fn render(
    model: &PaletteViewModel,
    scroll_handle: &gpui::ScrollHandle,
    viewport_width: Pixels,
    on_edits: OnTextEdits,
    window: &Window,
    cx: &App,
) -> gpui::AnyElement {
    let layout = layout(model, viewport_width, window);
    let footer = footer(model, &layout);
    let rendered_rows = model
        .rows
        .iter()
        .zip(&layout.signatures)
        .map(|(row, drawn)| match row {
            PaletteRow::Header(domain) => domain_header(domain, cx).into_any_element(),
            PaletteRow::Entry(entry) => {
                let drawn = drawn.clone().unwrap_or_else(|| DrawnSignature {
                    text: entry.signature.clone(),
                    cut: false,
                });
                result_row(entry, &drawn, layout.name_column, cx).into_any_element()
            }
        });

    div()
        .absolute()
        .top(TOP_OFFSET)
        .left(px(0.0))
        .right(px(0.0))
        .flex()
        .justify_center()
        .child(
            div()
                .debug_selector(|| "palette".to_string())
                // A click on the palette is the palette's alone, as on the file explorer.
                .occlude()
                .w(window_size::overlay_width(WIDTH, viewport_width))
                .flex()
                .flex_col()
                .bg(color::background(cx))
                .border_t(px(2.0))
                .border_b(px(2.0))
                .border_l(px(2.0))
                .border_r(px(2.0))
                .border_color(color::foreground(cx))
                .shadow(vec![BoxShadow {
                    color: color::palette_shadow(cx).into(),
                    offset: point(px(0.0), px(12.0)),
                    blur_radius: px(32.0),
                    spread_radius: px(0.0),
                }])
                .child(input_row(
                    &model.input,
                    model.match_count,
                    model.total,
                    on_edits,
                    cx,
                ))
                .child(div().h(px(2.0)).bg(color::foreground(cx)))
                .child(
                    div()
                        .id("palette-rows")
                        .flex()
                        .flex_col()
                        .max_h(MAX_ROWS_HEIGHT)
                        .overflow_y_scroll()
                        .track_scroll(scroll_handle)
                        .children(rendered_rows),
                )
                .child(div().h(px(1.0)).bg(color::hairline(cx)))
                .child(footer_row(footer, cx)),
        )
        .into_any_element()
}

/// How the rows are laid out at this width: the name column fitted to the widest signature, up to
/// half the row, and each Command row's signature as drawn, cut with `…` where it is wider.
pub struct PaletteLayout {
    pub name_column: Pixels,
    /// One per row of the model, `None` for a header.
    pub signatures: Vec<Option<DrawnSignature>>,
}

/// A row's signature as drawn: its text, ending in `…` when `cut`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawnSignature {
    pub text: String,
    pub cut: bool,
}

/// Measures each Command row's signature and fits the name column to them (`lib_shell`'s
/// [`fit_name_column`]): a signature wider than half the row is cut to it.
pub fn layout(model: &PaletteViewModel, viewport_width: Pixels, window: &Window) -> PaletteLayout {
    let panel = window_size::overlay_width(WIDTH, viewport_width);
    let row = panel - BORDER * 2.0 - ROW_PADDING * 2.0;
    let max = (row * 0.5).max(px(0.0));
    let measure = |text: &str| {
        text_width(window, text, type_scale::BODY, type_scale::WEIGHT_REGULAR) + BOLD_SLACK
    };
    let widths: Vec<Option<Pixels>> = model
        .rows
        .iter()
        .map(|row| match row {
            PaletteRow::Entry(entry) => Some(measure(&entry.signature)),
            PaletteRow::Header(_) => None,
        })
        .collect();
    let name_column = fit_name_column(widths.iter().flatten().copied(), max);
    let signatures = model
        .rows
        .iter()
        .zip(&widths)
        .map(|(row, width)| match (row, width) {
            (PaletteRow::Entry(entry), Some(width)) if *width > name_column => {
                Some(DrawnSignature {
                    text: cut(&entry.signature, name_column, &measure),
                    cut: true,
                })
            }
            (PaletteRow::Entry(entry), _) => Some(DrawnSignature {
                text: entry.signature.clone(),
                cut: false,
            }),
            (PaletteRow::Header(_), _) => None,
        })
        .collect();
    PaletteLayout {
        name_column,
        signatures,
    }
}

/// The longest start of `signature` that fits `width` with `…` after it.
fn cut(signature: &str, width: Pixels, measure: &impl Fn(&str) -> Pixels) -> String {
    let mut ends: Vec<usize> = signature.char_indices().map(|(at, _)| at).collect();
    while let Some(end) = ends.pop() {
        let text = format!("{}{ELLIPSIS}", signature[..end].trim_end());
        if measure(&text) <= width {
            return text;
        }
    }
    ELLIPSIS.to_string()
}

/// The status line under the rows: what [`PaletteViewModel::status`] gives in place of the keys
/// (the resolved Argument, or the selected row's signature when it is cut) with the hints still
/// meaningful beside it, else every key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteFooter {
    pub status: Option<String>,
    pub hints: String,
}

pub fn footer(model: &PaletteViewModel, layout: &PaletteLayout) -> PaletteFooter {
    let selected_cut = model
        .selected_row
        .and_then(|row| layout.signatures.get(row))
        .and_then(Option::as_ref)
        .is_some_and(|drawn| drawn.cut);
    let status = model.status(selected_cut);
    let keys = &model.keys;
    let hints: Vec<String> = match status {
        Some(_) => vec![
            crate::msg::desktop_palette_hint_complete(&keys.complete),
            crate::msg::desktop_palette_hint_run(&keys.run),
            crate::msg::desktop_palette_hint_close(&keys.close),
        ],
        None => hint_keys(keys),
    };
    PaletteFooter {
        status,
        hints: hints.join(" \u{b7} "),
    }
}

/// A domain header in the resting-state list (`PaletteRow::Header`) -- mirrors `bin-tui`'s own
/// section-header styling for its command popup (dim, extra-bold, uppercase, small).
fn domain_header(domain: &str, cx: &App) -> impl IntoElement {
    div()
        .px(px(16.0))
        .pt(px(10.0))
        .pb(px(4.0))
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .text_size(px(10.0))
        .text_color(color::faint_text(cx))
        .child(lib_locale::format::upper(domain))
}

/// The "1d" spec's input row: leading `:` (matching the key that opens it; the spec draws `>`),
/// the live query with its caret and selection, which the mouse edits (`palette-input`), and the
/// right-aligned match count.
fn input_row(
    input: &TextFieldView,
    match_count: usize,
    total: usize,
    on_edits: OnTextEdits,
    cx: &App,
) -> impl IntoElement {
    let frame = div()
        .id("palette-input")
        .debug_selector(|| "palette-input".to_string())
        .flex_1()
        .min_w(px(0.0));
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(16.0))
        .py(px(12.0))
        .font_weight(gpui::FontWeight::EXTRA_BOLD)
        .text_size(px(15.0))
        .text_color(color::foreground(cx))
        .child(":")
        .child(editable(frame, "palette-input", input, on_edits, cx))
        .child(
            div()
                .font_weight(gpui::FontWeight::NORMAL)
                .text_size(px(11.5))
                .text_color(color::muted(cx))
                .child(crate::msg::desktop_palette_match_count(
                    &match_count.to_string(),
                    &total.to_string(),
                )),
        )
}

/// One result row: the signature, the command name with its matched substring picked out and its
/// Argument placeholders muted after it, then the binding column (an em dash when the command has
/// none), then the description -- selected styling inverts per the "1d" spec ("Selected result:
/// ink fill, ground text, accent-on-dark substring").
fn result_row(
    entry: &PaletteEntryRow,
    drawn: &DrawnSignature,
    name_column: Pixels,
    cx: &App,
) -> impl IntoElement {
    let (bg, text, matched, description_color, binding_color) = if entry.selected {
        (
            Some(color::selection_background(cx)),
            color::selection_text(cx),
            color::selection_accent_text(cx),
            color::selection_muted(cx),
            color::selection_muted(cx),
        )
    } else {
        (
            None,
            color::foreground(cx),
            color::accent_text(cx),
            color::muted(cx),
            color::faint_text(cx),
        )
    };
    // The placeholders take the description's muted colour, so they read as the Command's syntax
    // rather than its name.
    let placeholder_color = description_color;

    div()
        .when_some(bg, |this, bg| this.bg(bg))
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(16.0))
        .py(px(8.0))
        .child(
            div()
                .w(name_column)
                .flex_none()
                .overflow_hidden()
                .whitespace_nowrap()
                .flex()
                .text_color(text)
                .child(highlighted_name(entry, &drawn.text, matched, text))
                .child(
                    div()
                        .text_color(placeholder_color)
                        .child(drawn.text.get(entry.name.len()..).unwrap_or("").to_string()),
                ),
        )
        .child(
            div()
                .w(BINDING_COLUMN_WIDTH)
                .flex_none()
                .text_size(px(11.5))
                .text_color(binding_color)
                .child(entry.key.clone()),
        )
        .child(
            div()
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(description_color)
                .child(entry.description.clone()),
        )
}

/// The "1d" spec's footer, the palette's status line, below the rule under the result list: the
/// status, when there is one, then the hints, right-aligned beside it.
fn footer_row(footer: PaletteFooter, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(|| "palette-status".to_string())
        .flex()
        .gap(COLUMN_GAP)
        .px(ROW_PADDING)
        .py(px(8.0))
        .text_size(px(11.5))
        .text_color(color::muted(cx))
        .when_some(footer.status, |this, status| {
            this.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(color::foreground(cx))
                    .child(status),
            )
        })
        .child(div().flex_none().child(footer.hints))
}

/// Every key the palette answers to, as bound now, in the handoff's own order and wording.
fn hint_keys(keys: &PaletteKeys) -> Vec<String> {
    vec![
        crate::msg::desktop_palette_hint_select(&keys.step_previous, &keys.step_next),
        crate::msg::desktop_palette_hint_complete(&keys.complete),
        crate::msg::desktop_palette_hint_run(&keys.run),
        crate::msg::desktop_palette_hint_history(&keys.history),
        crate::msg::desktop_palette_hint_close(&keys.close),
    ]
}

/// The name, as far as `drawn` shows it, with the part the query matched in `matched_color` at
/// extra-bold weight and the rest in `default_color`; at rest nothing is picked out.
fn highlighted_name(
    entry: &PaletteEntryRow,
    drawn: &str,
    matched_color: gpui::Rgba,
    default_color: gpui::Rgba,
) -> gpui::AnyElement {
    let name = drawn.get(..entry.name.len()).unwrap_or(drawn);
    let Some(range) = entry
        .matched
        .clone()
        .filter(|range| name.get(range.clone()).is_some())
    else {
        return div()
            .text_color(default_color)
            .child(name.to_string())
            .into_any_element();
    };

    div()
        .flex()
        .child(name[..range.start].to_string())
        .child(
            div()
                .font_weight(gpui::FontWeight::EXTRA_BOLD)
                .text_color(matched_color)
                .child(name[range.clone()].to_string()),
        )
        .child(name[range.end..].to_string())
        .into_any_element()
}
