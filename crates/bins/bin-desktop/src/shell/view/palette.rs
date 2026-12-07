//! The floating command palette (`docs/ux/desktop-mockups/01-shell/README.md`'s "1d" spec, the
//! Shell's `:`/`InputMode::Command` state), drawn from `lib-shell`'s palette Presenter's view model
//! (`lib_shell::palette`), which holds the input, matching, selection and history (#1063), and the
//! window onto the rows that follows the selection. What is left here is gpui's: the layout, the
//! muted Unavailable rows, the scroll bar's thumb and the "N more below" line.

use std::rc::Rc;

use gpui::{App, BoxShadow, Pixels, Rgba, ScrollDelta, Window, div, point, prelude::*, px};
use lib_shell::{
    PaletteEntryRow, PaletteHint, PaletteRow, PaletteViewModel, Thumb, fit_name_column,
};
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

/// How many rows the palette shows, group headers counted, before the rest scroll out of view:
/// about the height the registry's 14 commands took before domain headers existed (issue #144).
pub const VISIBLE_ROWS: usize = 12;

/// A Command row's height and a group header's, fixed so the scroll bar's thumb can be placed in
/// pixels.
const ROW_HEIGHT: Pixels = px(36.0);
const HEADER_HEIGHT: Pixels = px(26.0);

/// The description bar under the list: its height, its vertical padding and its text size.
const DESCRIPTION_HEIGHT: Pixels = px(34.0);
const DESCRIPTION_PADDING_Y: Pixels = px(8.0);
const DESCRIPTION_TEXT_SIZE: Pixels = px(12.0);

/// The scroll bar (#1574): a thin thumb with no track, inset from the panel's inner edge and from
/// the list's top and bottom, never shorter than [`THUMB_MIN`].
const THUMB_WIDTH: Pixels = px(3.0);
const THUMB_INSET: Pixels = px(3.0);
const THUMB_END_INSET: Pixels = px(4.0);
const THUMB_MIN: Pixels = px(16.0);
const THUMB_OPACITY: f32 = 0.7;

/// A click on the visible row (group headers counted), with its click count, `2` for a
/// double-click.
pub type OnRowClick = Rc<dyn Fn(usize, usize, &mut Window, &mut App)>;
/// The pointer entering a visible row, or leaving the rows with `None`.
pub type OnRowHover = Rc<dyn Fn(Option<usize>, &mut Window, &mut App)>;
/// The wheel turned over the rows, in rows towards the end of the list ([`wheel_rows`]).
pub type OnWheel = Rc<dyn Fn(f32, &mut Window, &mut App)>;

/// What the palette's rows send the mouse to (#1723): the root Router's handlers.
#[derive(Clone)]
pub struct PaletteMouse {
    pub on_row_click: OnRowClick,
    pub on_row_hover: OnRowHover,
    pub on_wheel: OnWheel,
}

/// The floating overlay: `position: absolute`, centred at [`TOP_OFFSET`] from the window's top
/// edge (the "1d" spec's `left: 50%; transform: translateX(-50%)`, achieved here with a full-width
/// absolute row that centres its one child, since `gpui` has no transform to recentre).
/// Only the rows in the Presenter's window are drawn; `on_edits` takes the mouse's edits to the
/// input (`form::text_box`), and `mouse` the rows' clicks, hover and wheel.
pub fn render(
    model: &PaletteViewModel,
    viewport_width: Pixels,
    on_edits: OnTextEdits,
    mouse: &PaletteMouse,
    window: &Window,
    cx: &App,
) -> gpui::AnyElement {
    let layout = layout(model, viewport_width, window);
    let footer = footer(model, &layout);
    let visible = model.visible_rows();
    let list_height = visible
        .iter()
        .map(|row| match row {
            PaletteRow::Header(_) => HEADER_HEIGHT,
            PaletteRow::Entry(_) => ROW_HEIGHT,
        })
        .fold(px(0.0), |height, row| height + row);
    let rendered_rows =
        visible
            .iter()
            .zip(&layout.signatures)
            .enumerate()
            .map(|(index, (row, drawn))| {
                let row = match row {
                    PaletteRow::Header(domain) => div().child(domain_header(domain, cx)),
                    PaletteRow::Entry(entry) => {
                        let drawn = drawn.clone().unwrap_or_else(|| DrawnSignature {
                            text: entry.typed(),
                            cut: false,
                        });
                        result_row(entry, &drawn, layout.name_column, cx)
                            .cursor_pointer()
                            // The shade follows the Presenter's hover, the bar's row, not the
                            // pointer.
                            .when(entry.shaded(), |this| this.bg(color::hover(cx)))
                    }
                };
                // Every row, a header too, sends its index: the Presenter decides that a header
                // rests the hover on no row and that a click on one does nothing.
                row.id(("palette-row", index))
                    .debug_selector(move || format!("palette-row-{index}"))
                    .on_click({
                        let on_row_click = mouse.on_row_click.clone();
                        move |event, window, cx| {
                            on_row_click(index, event.click_count(), window, cx);
                        }
                    })
                    .on_hover({
                        let on_row_hover = mouse.on_row_hover.clone();
                        move |entered, window, cx| {
                            // Leaving a row is the next row's entering, or the rows' leaving.
                            if *entered {
                                on_row_hover(Some(index), window, cx);
                            }
                        }
                    })
                    .into_any_element()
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
                        .relative()
                        .on_hover({
                            let on_row_hover = mouse.on_row_hover.clone();
                            move |entered, window, cx| {
                                if !*entered {
                                    on_row_hover(None, window, cx);
                                }
                            }
                        })
                        .on_scroll_wheel({
                            let on_wheel = mouse.on_wheel.clone();
                            move |event, window, cx| on_wheel(wheel_rows(event.delta), window, cx)
                        })
                        .flex()
                        .flex_col()
                        .children(rendered_rows)
                        .children(
                            model
                                .thumb
                                .map(|thumb| scroll_thumb(thumb, list_height, cx)),
                        ),
                )
                .when(model.more_below > 0, |this| {
                    this.child(more_below(model.more_below, cx))
                })
                .child(div().h(px(1.0)).bg(color::hairline(cx)))
                .child(description_bar(model.description(), cx))
                .child(div().h(px(1.0)).bg(color::hairline(cx)))
                .child(footer_row(footer, cx)),
        )
        .into_any_element()
}

/// The wheel's `delta` in rows towards the end of the list: a notch is one row, whatever its line
/// count (the platform reports a notch as several lines, so its size says nothing about the rows),
/// and a trackpad's smooth delta its share of a row's height. gpui's delta is positive scrolling
/// back towards the top, the Presenter's towards the end.
fn wheel_rows(delta: ScrollDelta) -> f32 {
    match delta {
        ScrollDelta::Lines(lines) if lines.y == 0.0 => 0.0,
        ScrollDelta::Lines(lines) => -lines.y.signum(),
        ScrollDelta::Pixels(pixels) => -(pixels.y / ROW_HEIGHT),
    }
}

/// How the rows in view are laid out at this width: the name column fitted to the widest
/// signature over every match the input lists (so it moves with the input, never as the list
/// scrolls), up to half the row, and each Command row's signature as drawn, cut with `…`
/// where it is wider.
pub struct PaletteLayout {
    pub name_column: Pixels,
    /// One per row in view ([`PaletteViewModel::visible_rows`]), `None` for a header.
    pub signatures: Vec<Option<DrawnSignature>>,
}

/// A row's signature as drawn: its text, the Command's leading `:` first, ending in `…` when
/// `cut`.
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
    let visible = model.visible_rows();
    let typed: Vec<Option<(String, Pixels)>> = visible
        .iter()
        .map(|row| match row {
            PaletteRow::Entry(entry) => {
                let text = entry.typed();
                let width = measure(&text);
                Some((text, width))
            }
            PaletteRow::Header(_) => None,
        })
        .collect();
    // Over every match, not the window: measured in pixels since the widest by characters need not
    // be the widest drawn in a proportional font.
    let name_column = fit_name_column(
        model.columns.every_typed.iter().map(|typed| measure(typed)),
        max,
    );
    let signatures = typed
        .into_iter()
        .map(|typed| {
            typed.map(|(text, width)| {
                if width > name_column {
                    DrawnSignature {
                        text: cut(&text, name_column, &measure),
                        cut: true,
                    }
                } else {
                    DrawnSignature { text, cut: false }
                }
            })
        })
        .collect();
    PaletteLayout {
        name_column,
        signatures,
    }
}

/// The longest start of `signature` that fits `width` with `…` after it.
fn cut(signature: &str, width: Pixels, measure: &impl Fn(&str) -> Pixels) -> String {
    // A longer start is never narrower, so the ends that fit come first: measure by halving
    // rather than once per character.
    let cut_at = |end: usize| format!("{}{ELLIPSIS}", signature[..end].trim_end());
    let ends: Vec<usize> = signature.char_indices().map(|(at, _)| at).collect();
    let fitting = ends.partition_point(|&end| measure(&cut_at(end)) <= width);
    match fitting.checked_sub(1) {
        Some(last) => cut_at(ends[last]),
        None => ELLIPSIS.to_string(),
    }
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
        .and_then(|row| row.checked_sub(model.window.start))
        .and_then(|row| layout.signatures.get(row))
        .and_then(Option::as_ref)
        .is_some_and(|drawn| drawn.cut);
    let status = model.status(selected_cut);
    let keys = &model.keys;
    let hints: Vec<String> = model
        .hints(selected_cut)
        .iter()
        .map(|hint| match hint {
            PaletteHint::Select => {
                crate::msg::desktop_palette_hint_select(&keys.step_previous, &keys.step_next)
            }
            PaletteHint::Complete => crate::msg::desktop_palette_hint_complete(&keys.complete),
            PaletteHint::Run => crate::msg::desktop_palette_hint_run(&keys.run),
            PaletteHint::History => crate::msg::desktop_palette_hint_history(&keys.history),
            PaletteHint::Close => crate::msg::desktop_palette_hint_close(&keys.close),
        })
        .collect();
    PaletteFooter {
        status,
        hints: hints.join(" \u{b7} "),
    }
}

/// A domain header in the resting-state list (`PaletteRow::Header`) -- mirrors `bin-tui`'s own
/// section-header styling for its command popup (dim, extra-bold, uppercase, small).
fn domain_header(domain: &str, cx: &App) -> impl IntoElement {
    div()
        .h(HEADER_HEIGHT)
        .flex()
        .items_end()
        .px(px(16.0))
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

/// One result row: the signature, the command name after its `:` with its matched substring picked
/// out and its Argument placeholders muted after it, then the binding column (an em dash when the
/// command has none), then the description -- selected styling inverts per the "1d" spec
/// ("Selected result: ink fill, ground text, accent-on-dark substring"). An Unavailable row is
/// muted throughout, selected or not, with nothing picked out (b13145f's cards).
fn result_row(
    entry: &PaletteEntryRow,
    drawn: &DrawnSignature,
    name_column: Pixels,
    cx: &App,
) -> gpui::Div {
    let (bg, text, matched, description_color, binding_color) = if entry.unavailable.is_some() {
        let faint = if entry.selected {
            color::selection_muted(cx)
        } else {
            color::faint_text(cx)
        };
        (
            entry.selected.then(|| color::selection_background(cx)),
            faint,
            faint,
            faint,
            faint,
        )
    } else if entry.selected {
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

    let name_end = entry.typed_name_end();
    div()
        .when_some(bg, |this, bg| this.bg(bg))
        .h(ROW_HEIGHT)
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(16.0))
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
                        .child(drawn.text.get(name_end..).unwrap_or("").to_string()),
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

/// The description bar between the list's rule and the status line: the hovered row's
/// description, else the selected row's, 12px muted italic on the `palette_description` shade, cut with `…` on one line,
/// blank with nothing selected. Its height holds with no text so the panel never resizes.
fn description_bar(description: Option<&str>, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(|| "palette-description".to_string())
        .flex()
        .px(ROW_PADDING)
        .py(DESCRIPTION_PADDING_Y)
        .h(DESCRIPTION_HEIGHT)
        .bg(color::palette_description(cx))
        .text_size(DESCRIPTION_TEXT_SIZE)
        .italic()
        .text_color(color::muted(cx))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(description.unwrap_or_default().to_string()),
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
        .bg(color::chrome(cx))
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

/// The `:` and name, as far as `drawn` shows them, with the part the query matched in
/// `matched_color` at extra-bold weight and the rest in `default_color`; at rest, and on an
/// Unavailable row, nothing is picked out.
fn highlighted_name(
    entry: &PaletteEntryRow,
    drawn: &str,
    matched_color: Rgba,
    default_color: Rgba,
) -> gpui::AnyElement {
    let name = drawn.get(..entry.typed_name_end()).unwrap_or(drawn);
    let Some(range) = entry
        .typed_matched()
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

/// The scroll bar's thumb over a list `list_height` tall: `thumb`'s share of the track between the
/// list's end insets, at least [`THUMB_MIN`], placed so it reaches the track's end with the list's.
fn scroll_thumb(thumb: Thumb, list_height: Pixels, cx: &App) -> impl IntoElement {
    let track = (list_height - THUMB_END_INSET * 2.0).max(px(0.0));
    let length = (track * thumb.length).max(THUMB_MIN).min(track);
    let travel = 1.0 - thumb.length;
    let along = if travel > 0.0 {
        (thumb.offset / travel).clamp(0.0, 1.0)
    } else {
        0.0
    };
    div()
        .debug_selector(|| "palette-thumb".to_string())
        .absolute()
        .right(THUMB_INSET)
        .top(THUMB_END_INSET + (track - length) * along)
        .w(THUMB_WIDTH)
        .h(length)
        .rounded(px(2.0))
        .bg(Rgba {
            a: THUMB_OPACITY,
            ..color::muted(cx)
        })
}

/// "… N more below", full width under the rows while the last is out of view.
fn more_below(count: usize, cx: &App) -> impl IntoElement {
    div()
        .debug_selector(|| "palette-more-below".to_string())
        .px(ROW_PADDING)
        .py(px(6.0))
        .text_size(px(12.0))
        .text_color(color::faint_text(cx))
        .child(lib_locale::msg::palette_more_below(&count.to_string()))
}

#[cfg(test)]
mod tests {
    use gpui::point;

    use super::*;

    #[test]
    fn a_notch_is_one_row_whatever_its_line_count_and_a_trackpad_its_share() {
        let lines = |y| wheel_rows(ScrollDelta::Lines(point(0.0, y)));
        assert!((lines(-3.0) - 1.0).abs() < f32::EPSILON);
        assert!((lines(1.0) - -1.0).abs() < f32::EPSILON);
        assert!(lines(0.0).abs() < f32::EPSILON);
        let pixels = wheel_rows(ScrollDelta::Pixels(point(px(0.0), -ROW_HEIGHT / 2.0)));
        assert!((pixels - 0.5).abs() < f32::EPSILON);
    }
}
