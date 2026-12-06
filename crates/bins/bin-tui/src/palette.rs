//! The command palette (`:`), on `lib-shell`'s `PalettePresenter` over the shared keymaps
//! (ADR-0065, `docs/ux/tui-mockups/08-command-palette/README.md`). The Presenter holds the input,
//! matching, ranking, completion, the history and the window onto the rows; this module only lists
//! the Commands with what the TUI can run now and draws the view model.
//!
//! The listing is the whole Command set, as the Desktop's is: the global keymap's, `lib-settings`'
//! page and Colour Commands, then every module keymap's, each under its `docs/commands.md` group.
//! What the TUI hasn't built is listed [`lib_shell::Unavailable::NotYetBuilt`], and running one
//! shows where it will be (`PaletteEffect::noun`), so the listing never depends on which Views the
//! TUI hosts.

use std::sync::LazyLock;

use lib_core::configuration::KeyBindingConfig;
use lib_settings::SettingsPage as Page;
use lib_shell::palette::{PaletteCommand, PalettePresenter};
use lib_shell::{
    DialogCommand, NotYetBuiltViewModel, PaletteEntryRow, PaletteHint, PaletteRow,
    PaletteViewModel, fit_name_column,
};
use lib_viper::keymap::{Keymap, PageBinding};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use crate::colours::Colours;
use crate::format::clip;
use crate::shell::TuiRun;

/// Where a module Command acts: a Settings page, a screen, or a screen no Client has built yet.
pub(crate) type ModulePage = lib_commands::ModulePage;

/// The effect each palette entry carries.
pub(crate) type Effect = lib_commands::Effect;

/// The palette's Presenter as the Shell holds it.
pub(crate) type Presenter = PalettePresenter<Effect>;

/// Every Command the palette lists under `config`, which the palette lists in `docs/commands.md`'s
/// group order, each Unavailable as its binding's mark, [`not_yet_built`] and the Ledger say.
pub(crate) fn listings(config: &KeyBindingConfig) -> Vec<lib_shell::Listing<Effect>> {
    lib_commands::listings_over(config, pages_as_drawn(config))
}

/// The palette's Presenter on the TUI's answers, [`not_yet_built`] and the screens it draws a
/// placeholder for (`crate::shell::placeholder`), beside the one Ledger rule
/// (`lib_commands::availability`), with no entries yet.
pub(crate) fn presenter() -> Presenter {
    Presenter::new(lib_commands::availability(
        not_yet_built,
        crate::shell::placeholder,
    ))
}

/// The palette under `config` with a Ledger open or not, as the TUI builds it ([`presenter`]) over
/// [`listings`]: for the tests that read what is listed, through its `PalettePresenter::entries`.
#[cfg(test)]
pub(crate) fn palette(config: &KeyBindingConfig, ledger_open: bool) -> Presenter {
    let mut palette = presenter();
    palette.set_listings(&listings(config), ledger_open);
    palette
}

/// Whether the TUI has no run for `effect`: what its run table, `crate::shell::run_table`, answers
/// with no Arguments under the default keys. The table finds a module Command by its command name,
/// not its chord, so the default keys answer for every config. A Command whose shared Presenter has
/// no run is marked on its binding instead (`Binding::not_yet_built`), which its listing carries
/// ([`pages_as_drawn`]).
pub(crate) fn not_yet_built(effect: &Effect) -> bool {
    /// The default keys, built once: every unlisted module key asks this.
    static DEFAULT_KEYS: LazyLock<KeyBindingConfig> = LazyLock::new(KeyBindingConfig::default);
    crate::shell::run_table(effect, &[], &DEFAULT_KEYS) == TuiRun::NotBuilt
}

/// Whether `page` draws the TUI's own form rather than the shared Presenter its bindings' marks
/// describe: its legacy Settings pages, Sync server and Backups (#898, until #805).
fn draws_its_own_form(page: Page) -> bool {
    matches!(page, Page::SyncServer | Page::Backups)
}

/// `lib_commands::module_pages`, with every binding's mark cleared on a legacy Settings page: there
/// the TUI draws its own form, not the shared Presenter the marks describe, so its run table alone
/// says what runs, through [`not_yet_built`] (until #805).
fn pages_as_drawn(config: &KeyBindingConfig) -> Vec<(ModulePage, Vec<PageBinding>)> {
    let mut pages = lib_commands::module_pages(config);
    for (page, bindings) in &mut pages {
        if matches!(*page, lib_shell::ActiveView::Settings(settings_page) if draws_its_own_form(settings_page))
        {
            for binding in bindings.iter_mut() {
                binding.not_yet_built = false;
            }
        }
    }
    pages
}

/// The palette's width in cells: a narrower terminal shrinks it to keep [`SIDE_MARGIN`] a side
/// ([`placement`], #1713).
const WIDTH: u16 = 120;

/// Cells kept clear on each side of a terminal too narrow for [`WIDTH`].
const SIDE_MARGIN: u16 = 4;

/// The frame row the palette's top border sits on.
const TOP: u16 = 2;

/// Rows kept clear under the palette's bottom border: the blank row and the hint bar.
const BOTTOM_MARGIN: u16 = 2;

/// Rows inside the border that are not Command rows: the prompt, its rule, the "N more below"
/// line's place, a rule, the description bar, a rule and the status line.
const CHROME_ROWS: u16 = 7;

/// Cells between the name, key and description columns.
const COLUMN_GAP: usize = 2;

/// Draws the open palette over `area`, the whole frame, telling the Presenter how many rows fit
/// first so the window it returns is the one drawn. Nothing while it is closed. Its height is
/// fixed by the frame, not the rows, so filtering never grows or shrinks it; a short list leaves
/// blank rows.
pub(crate) fn render(
    frame: &mut Frame<'_>,
    area: Rect,
    presenter: &mut Presenter,
    keymap: &Keymap<PaletteCommand>,
    dialog_keymap: &Keymap<DialogCommand>,
    c: &Colours,
) {
    let (x, y, width, height) = placement(area);
    let body_height = height.saturating_sub(2 + CHROME_ROWS).max(1);
    presenter.set_capacity(usize::from(body_height));
    let Some(model) = presenter.view_model(keymap, dialog_keymap) else {
        return;
    };
    let popup = Rect {
        x,
        y,
        width,
        height,
    };

    frame.render_widget(Clear, popup);
    let block = Block::bordered();
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(body_height),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .split(inner);

    let rule = || Line::from("\u{2500}".repeat(usize::from(inner.width)));
    frame.render_widget(prompt_line(&model, inner.width, c), layout[0]);
    frame.render_widget(rule(), layout[1]);

    // The scroll bar takes the body's last column only while the list overflows.
    let rows_area = if model.thumb.is_some() {
        Rect {
            width: layout[2].width.saturating_sub(1),
            ..layout[2]
        }
    } else {
        layout[2]
    };
    let selected_cut = render_rows(frame, rows_area, &model, c);
    if model.thumb.is_some() {
        render_scrollbar(frame, layout[2], &model, c);
    }
    if model.more_below > 0 {
        frame.render_widget(
            Line::from(lib_locale::msg::palette_more_below(
                &model.more_below.to_string(),
            ))
            .style(c.muted()),
            layout[3],
        );
    }
    frame.render_widget(rule(), layout[4]);
    frame.render_widget(
        Paragraph::new(description_bar(&model, inner.width)).style(c.palette_description()),
        layout[5],
    );
    frame.render_widget(rule(), layout[6]);
    frame.render_widget(
        Paragraph::new(status_line(&model, selected_cut, c)).style(c.status_bar()),
        layout[7],
    );
}

/// The palette's left edge, top, width and height: centred, [`WIDTH`] wide or the frame less
/// [`SIDE_MARGIN`] a side, its top on row [`TOP`] and its bottom [`BOTTOM_MARGIN`] rows above
/// the hint bar, the frame's last row.
fn placement(area: Rect) -> (u16, u16, u16, u16) {
    let width = WIDTH
        .min(area.width.saturating_sub(2 * SIDE_MARGIN))
        .max(1)
        .min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let top = TOP.min(area.height.saturating_sub(1));
    let height = area.height.saturating_sub(top + BOTTOM_MARGIN).max(1);
    (x, area.y + top, width, height)
}

/// The description bar: the selected row's description, cut with `…` to `width` and never
/// wrapped; blank with nothing selected.
fn description_bar(model: &PaletteViewModel, width: u16) -> Line<'static> {
    Line::from(
        model
            .description()
            .map(|description| clip(description, usize::from(width)))
            .unwrap_or_default(),
    )
}

/// `:` and the input with its caret, the match count flush right.
fn prompt_line(model: &PaletteViewModel, width: u16, c: &Colours) -> Line<'static> {
    let count = crate::msg::tui_palette_match_count(
        &crate::format::count(i64::try_from(model.match_count).unwrap_or(i64::MAX)),
        &crate::format::count(i64::try_from(model.total).unwrap_or(i64::MAX)),
    );
    let left = format!(":{}\u{258c}", model.input.text);
    let room = usize::from(width).saturating_sub(count.chars().count());
    let left: String = left.chars().take(room).collect();
    Line::from(vec![
        Span::styled(
            format!("{left:<room$}"),
            Style::default().add_modifier(Modifier::BOLD),
        ),
        Span::styled(count, c.muted()),
    ])
}

/// The rows in view: each group's header at rest, each Command's signature (its placeholders
/// muted), key and description, the selected row reversed and an Unavailable row muted. Returns
/// whether the selected row's signature was cut to the name column.
fn render_rows(frame: &mut Frame<'_>, area: Rect, model: &PaletteViewModel, c: &Colours) -> bool {
    let visible = model.visible_rows();
    let row_width = usize::from(area.width);
    // Sized over every match the input lists, not the rows in view, so the columns hold still while
    // the list scrolls and move only when the input changes. `widest_typed` already counts the `:`.
    let name_column = fit_name_column([model.columns.widest_typed.chars().count()], row_width / 2);
    let key_column = model.columns.widest_key.chars().count();

    let mut selected_cut = false;
    for (index, row) in visible.iter().enumerate() {
        let Ok(offset) = u16::try_from(index) else {
            break;
        };
        let line_area = Rect {
            y: area.y + offset,
            height: 1,
            ..area
        };
        if line_area.y >= area.bottom() {
            break;
        }
        let line = match row {
            PaletteRow::Header(group) => {
                Line::from(pad(&lib_locale::format::upper(group), row_width))
                    .style(c.muted().add_modifier(Modifier::BOLD))
            }
            PaletteRow::Entry(entry) => {
                let (line, cut) = entry_line(entry, name_column, key_column, row_width, c);
                if entry.selected {
                    selected_cut = cut;
                }
                line
            }
        };
        frame.render_widget(line, line_area);
    }
    selected_cut
}

/// One Command's row, and whether its signature was cut.
fn entry_line(
    entry: &PaletteEntryRow,
    name_column: usize,
    key_column: usize,
    row_width: usize,
    c: &Colours,
) -> (Line<'static>, bool) {
    let base = if entry.selected {
        c.selection()
    } else {
        Style::default()
    };
    let unavailable = entry.unavailable.is_some();
    let text_style = if unavailable {
        base.patch(c.muted())
    } else {
        base
    };
    let placeholder_style = base.patch(c.muted());

    let full = entry.typed();
    let cut = full.chars().count() > name_column;
    let shown = clip(&full, name_column);
    // The name is the signature up to its first placeholder; the rest is drawn muted. A cut that
    // ends inside the name leaves it all name.
    let name_end = entry.typed_name_end();
    let name_part = shown.get(..name_end).unwrap_or(&shown).to_string();
    let rest = shown.get(name_end..).unwrap_or_default().to_string();
    let mut spans = Vec::new();
    match entry
        .typed_matched()
        .filter(|range| name_part.get(range.clone()).is_some())
    {
        Some(range) => {
            spans.push(Span::styled(
                name_part[..range.start].to_string(),
                text_style,
            ));
            spans.push(Span::styled(
                name_part[range.clone()].to_string(),
                base.patch(c.accent()).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(name_part[range.end..].to_string(), text_style));
        }
        None => spans.push(Span::styled(name_part, text_style)),
    }
    spans.push(Span::styled(rest, placeholder_style));
    let drawn = shown_width(&spans);
    spans.push(Span::styled(
        " ".repeat(name_column.saturating_sub(drawn) + COLUMN_GAP),
        base,
    ));
    spans.push(Span::styled(
        format!("{:<key_column$}", entry.key),
        text_style,
    ));
    let used = name_column + COLUMN_GAP + key_column + COLUMN_GAP;
    spans.push(Span::styled(" ".repeat(COLUMN_GAP), base));
    let room = row_width.saturating_sub(used);
    spans.push(Span::styled(fit(&entry.description, room), text_style));
    (Line::from(spans), cut)
}

fn shown_width(spans: &[Span<'_>]) -> usize {
    spans.iter().map(|span| span.content.chars().count()).sum()
}

/// `text` padded or cut with `…` to exactly `width` cells, so a selected row's style covers it.
fn fit(text: &str, width: usize) -> String {
    pad(&clip(text, width), width)
}

fn pad(text: &str, width: usize) -> String {
    let cut: String = text.chars().take(width).collect();
    format!("{cut:<width$}")
}

/// The scroll bar one column in from the right border, sized and placed as the view model's
/// window says (#1574): a muted `▐` thumb with no track or end symbols.
fn render_scrollbar(frame: &mut Frame<'_>, body: Rect, model: &PaletteViewModel, c: &Colours) {
    let track = Rect {
        x: body.right().saturating_sub(1),
        width: 1,
        ..body
    };
    let Some(thumb) = model.thumb else {
        return;
    };
    let viewport = model.window.len();
    // The view model builds only the rows in view, so the list's length and the window's top come
    // back from the thumb's shares of it.
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a palette lists a few hundred rows at most, well inside f32's exact integers, and \
                  the shares are positive"
    )]
    let (len, top) = {
        let len = (viewport as f32 / thumb.length).round() as usize;
        (len, (thumb.offset * len as f32).round() as usize)
    };
    // A content length one past the last top makes ratatui's thumb the window's share of the rows.
    let mut state = ScrollbarState::new(len.saturating_sub(viewport) + 1)
        .position(top)
        .viewport_content_length(viewport);
    let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
        .thumb_symbol("\u{2590}")
        .thumb_style(c.muted())
        .track_symbol(None)
        .begin_symbol(None)
        .end_symbol(None);
    frame.render_stateful_widget(scrollbar, track, &mut state);
}

/// The status line: what the view model shows in place of the keys, with the keys still meaningful
/// beside it, else every key.
fn status_line(model: &PaletteViewModel, selected_cut: bool, c: &Colours) -> Line<'static> {
    let keys = &model.keys;
    let status = model.status(selected_cut);
    let hints = model.hints(selected_cut).iter().map(|hint| match hint {
        PaletteHint::Select => (
            format!("{}/{}", keys.step_previous, keys.step_next),
            crate::msg::tui_palette_hint_select(),
        ),
        PaletteHint::Complete => (
            keys.complete.clone(),
            crate::msg::tui_palette_hint_complete(),
        ),
        PaletteHint::Run => (keys.run.clone(), crate::msg::tui_palette_hint_run()),
        PaletteHint::History => (keys.history.clone(), crate::msg::tui_palette_hint_history()),
        PaletteHint::Close => (keys.close.clone(), crate::msg::tui_palette_hint_close()),
    });
    let mut spans = Vec::new();
    if let Some(status) = status {
        spans.push(Span::raw(status));
        spans.push(Span::raw("  "));
    }
    for (index, (key, label)) in hints.enumerate() {
        if index > 0 {
            spans.push(Span::raw("  "));
        }
        spans.push(Span::styled(
            key,
            Style::default().add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(label, c.muted()));
    }
    Line::from(spans)
}

/// Width of the "not yet built" Dialog in cells.
const NOT_YET_BUILT_WIDTH: u16 = 56;

/// Draws `lib-shell`'s "not yet built" Dialog over `area`: titled with the Command's name, over the
/// line saying it isn't built.
pub(crate) fn render_not_yet_built(
    frame: &mut Frame<'_>,
    area: Rect,
    model: &NotYetBuiltViewModel,
) {
    let width = NOT_YET_BUILT_WIDTH.min(area.width);
    let popup = Rect {
        x: area.x + area.width.saturating_sub(width) / 2,
        y: area.y + (area.height / 3).max(1),
        width,
        height: 5.min(area.height),
    };
    frame.render_widget(Clear, popup);
    let block = Block::bordered().title(format!(" :{} ", model.title));
    let inner = block.inner(popup);
    frame.render_widget(block, popup);
    frame.render_widget(
        Paragraph::new(vec![Line::raw(""), Line::raw(format!(" {}", model.body))]),
        inner,
    );
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use lib_shell::{Noun, Unavailable};

    use super::*;

    fn named(name: &str, ledger_open: bool) -> Option<lib_shell::PaletteEntry<Effect>> {
        palette(&KeyBindingConfig::default(), ledger_open)
            .entries()
            .iter()
            .find(|entry| entry.name == name)
            .cloned()
    }

    #[test]
    fn every_command_is_listed_once() {
        let entries = palette(&KeyBindingConfig::default(), true)
            .entries()
            .to_vec();
        let names: HashSet<_> = entries.iter().map(|entry| entry.name).collect();
        assert_eq!(names.len(), entries.len());
        for name in [
            "open",
            "exit",
            "units new",
            "bills pay",
            "colour-theme",
            "logs clear",
        ] {
            assert!(names.contains(name), "{name} is not listed");
        }
    }

    /// A module layer the TUI left out shows its Commands' descriptions as `⟦id⟧` (a debug
    /// build's mark for a Message missing from every Catalogue).
    #[test]
    fn every_description_is_a_message_the_tui_loads() {
        crate::locale::init_for_tests();
        let missing: Vec<String> = palette(&KeyBindingConfig::default(), true)
            .entries()
            .iter()
            .map(|entry| (entry.description)())
            .filter(|description| description.starts_with('⟦'))
            .collect();
        assert!(missing.is_empty(), "missing Messages: {missing:?}");
    }

    #[test]
    fn what_the_tui_runs_is_available_with_a_ledger_open() {
        for name in [
            "open",
            "close",
            "help",
            "toasts toggle",
            "dashboard",
            "accounts",
            "categories",
            "settings",
            "settings history",
            "units set-base",
            "sync-server edit",
            "backups edit-git",
        ] {
            let entry = named(name, true).expect("listed");
            assert_eq!(entry.unavailable, None, "{name}");
        }
    }

    #[test]
    fn what_the_tui_has_not_built_is_not_yet_built_with_or_without_a_ledger() {
        for ledger_open in [true, false] {
            for name in [
                "bills",
                "transactions",
                "tags",
                "payees",
                "balance-checks",
                "colour-theme",
                "backups remove-api-keys",
                "sync-server sync",
                "backups create",
                "logs clear",
                "accounts new",
                "sidebar toggle",
            ] {
                let entry = named(name, ledger_open).expect("listed");
                assert_eq!(entry.unavailable, Some(Unavailable::NotYetBuilt), "{name}");
            }
        }
    }

    #[test]
    fn a_listed_command_is_not_yet_built_exactly_when_the_run_table_or_its_kept_mark_says_so() {
        let config = KeyBindingConfig::default();
        let palette = palette(&config, true);
        let mut checked = 0;
        for listing in listings(&config) {
            let lib_viper::keymap::Palette::Listed { name, .. } = listing.binding.palette else {
                continue;
            };
            let entry = palette
                .entries()
                .iter()
                .find(|entry| entry.name == name)
                .expect("every listed binding has an entry");
            let not_built =
                crate::shell::run_table(&listing.effect, &[], &config) == TuiRun::NotBuilt;
            assert_eq!(
                entry.unavailable == Some(Unavailable::NotYetBuilt),
                not_built || listing.binding.not_yet_built,
                "{name}"
            );
            checked += 1;
        }
        assert_eq!(checked, palette.entries().len());
    }

    #[test]
    fn a_command_needing_a_ledger_is_unavailable_with_none_open() {
        for name in ["close", "settings ledger", "units new"] {
            let entry = named(name, false).expect("listed");
            assert_eq!(entry.unavailable, Some(Unavailable::NoOpenLedger), "{name}");
        }
        for name in [
            "open",
            "new",
            "exit",
            "help",
            "dashboard",
            "settings",
            "settings general",
        ] {
            assert_eq!(
                named(name, false).expect("listed").unavailable,
                None,
                "{name}"
            );
        }
    }

    #[test]
    fn a_screens_commands_show_its_placeholder_and_a_settings_pages_do_not() {
        let effect = |name| named(name, true).expect("listed").effect;
        assert_eq!(effect("budgets new").noun(), Some(Noun::Budgets));
        assert_eq!(effect("bills").noun(), Some(Noun::Bills));
        assert_eq!(effect("logs clear").noun(), None);
        assert_eq!(effect("accounts new").noun(), None);
    }
    /// The x each drawn Command's description starts at, found by its first words in the buffer.
    fn description_starts(
        buffer: &ratatui::buffer::Buffer,
        model: &PaletteViewModel,
    ) -> Vec<usize> {
        let lines: Vec<Vec<String>> = (0..buffer.area.height)
            .map(|y| {
                (0..buffer.area.width)
                    .map(|x| buffer[(x, y)].symbol().to_string())
                    .collect()
            })
            .collect();
        model
            .visible_rows()
            .iter()
            .filter_map(|row| match row {
                PaletteRow::Entry(entry) => Some(entry),
                PaletteRow::Header(_) => None,
            })
            .map(|entry| {
                let needle: Vec<String> = entry
                    .description
                    .chars()
                    .take(8)
                    .map(|ch| ch.to_string())
                    .collect();
                lines
                    .iter()
                    .find_map(|line| line.windows(needle.len()).position(|w| w == needle))
                    .expect("the row's description is drawn")
            })
            .collect()
    }

    #[test]
    fn the_description_column_starts_at_the_same_x_at_every_scroll_position() {
        use ratatui::{Terminal, backend::TestBackend};

        let config = KeyBindingConfig::default();
        let mut presenter = palette(&config, true);
        presenter.open();
        let keymap = lib_shell::palette::palette_keymap(&config);
        let dialog_keymap = lib_shell::dialog_keymap(&config);
        let c = Colours::default();
        let mut terminal = Terminal::new(TestBackend::new(100, 14)).expect("a test backend");

        let mut starts = Vec::new();
        for scroll in [0, 40] {
            for _ in 0..scroll {
                presenter.key("down", &keymap, &dialog_keymap);
            }
            terminal
                .draw(|frame| {
                    render(
                        frame,
                        frame.area(),
                        &mut presenter,
                        &keymap,
                        &dialog_keymap,
                        &c,
                    )
                })
                .expect("the palette draws");
            let model = presenter
                .view_model(&keymap, &dialog_keymap)
                .expect("the palette is open");
            starts.push(description_starts(terminal.backend().buffer(), &model));
        }

        let all: HashSet<usize> = starts.iter().flatten().copied().collect();
        assert_eq!(
            all.len(),
            1,
            "one description column across both windows: {starts:?}"
        );
    }

    /// `(x, y, width, height)` is what [`placement`] answers.
    #[test]
    fn the_palette_is_120_cells_wide_from_row_2_to_two_rows_above_the_hint_bar() {
        assert_eq!(placement(Rect::new(0, 0, 128, 30)), (4, 2, 120, 26));
    }

    #[test]
    fn a_96_column_terminal_keeps_4_cells_a_side() {
        assert_eq!(placement(Rect::new(0, 0, 96, 24)), (4, 2, 88, 20));
    }

    #[test]
    fn a_terminal_narrower_than_96_columns_still_keeps_4_cells_a_side() {
        assert_eq!(placement(Rect::new(0, 0, 70, 24)), (4, 2, 62, 20));
    }

    #[test]
    fn the_command_rows_are_the_height_less_the_border_and_chrome() {
        let rows = |width, height| placement(Rect::new(0, 0, width, height)).3 - 2 - CHROME_ROWS;
        assert_eq!(rows(128, 30), 17);
        assert_eq!(rows(96, 24), 11);
    }

    /// The palette under the default keys with a Ledger open or not, open and typed into.
    fn typed(text: &str, ledger_open: bool) -> Presenter {
        crate::locale::init_for_tests();
        let mut presenter = palette(&KeyBindingConfig::default(), ledger_open);
        presenter.open();
        for edit in lib_viper::typed(text) {
            presenter.edit(edit);
        }
        presenter
    }

    /// The frame's rows as text, after drawing `presenter` on a `width` by `height` terminal.
    fn drawn(presenter: &mut Presenter, width: u16, height: u16) -> Vec<String> {
        use ratatui::{Terminal, backend::TestBackend};

        crate::locale::init_for_tests();
        let config = KeyBindingConfig::default();
        let keymap = lib_shell::palette::palette_keymap(&config);
        let dialog_keymap = lib_shell::dialog_keymap(&config);
        let mut terminal = Terminal::new(TestBackend::new(width, height)).expect("a test backend");
        terminal
            .draw(|frame| {
                render(
                    frame,
                    frame.area(),
                    presenter,
                    &keymap,
                    &dialog_keymap,
                    &Colours::default(),
                );
            })
            .expect("the palette draws");
        let buffer = terminal.backend().buffer();
        (0..height)
            .map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect())
            .collect()
    }

    /// The palette's own rows as drawn on a `width` by `height` terminal, its top border first.
    fn palette_lines(presenter: &mut Presenter, width: u16, height: u16) -> Vec<String> {
        let lines = drawn(presenter, width, height);
        let (_, y, _, palette_height) = placement(Rect::new(0, 0, width, height));
        lines[usize::from(y)..usize::from(y + palette_height)].to_vec()
    }

    /// The description bar's text inside the border, trimmed: the row two above the bottom
    /// border's status line and rule.
    fn bar(presenter: &mut Presenter, width: u16, height: u16) -> String {
        let lines = palette_lines(presenter, width, height);
        inside(&lines[lines.len() - 4])
    }

    /// The status line inside the border, trimmed.
    fn status(presenter: &mut Presenter, width: u16, height: u16) -> String {
        let lines = palette_lines(presenter, width, height);
        inside(&lines[lines.len() - 2])
    }

    fn inside(line: &str) -> String {
        line.trim().trim_matches('\u{2502}').trim().to_string()
    }

    /// The description `name`'s listing carries.
    fn listed_description(name: &str) -> String {
        crate::locale::init_for_tests();
        (named(name, true).expect("listed").description)()
    }

    #[test]
    fn the_bar_shows_an_available_rows_description() {
        let mut presenter = typed("settings general", true);
        assert_eq!(
            bar(&mut presenter, 128, 30),
            listed_description("settings general")
        );
    }

    #[test]
    fn the_bar_shows_a_recent_rows_description() {
        let config = KeyBindingConfig::default();
        let keymap = lib_shell::palette::palette_keymap(&config);
        let dialog_keymap = lib_shell::dialog_keymap(&config);
        let mut presenter = typed("settings general", true);
        presenter.key("enter", &keymap, &dialog_keymap);
        presenter.open();
        presenter.key("ctrl+r", &keymap, &dialog_keymap);

        assert_eq!(
            bar(&mut presenter, 128, 30),
            listed_description("settings general")
        );
    }

    #[test]
    fn the_bar_shows_an_unavailable_rows_description_with_its_reason_on_the_status_line() {
        let mut presenter = typed("close", false);
        assert_eq!(bar(&mut presenter, 128, 30), listed_description("close"));
        let status = status(&mut presenter, 128, 30);
        assert!(
            status.contains(&Unavailable::NoOpenLedger.reason()),
            "{status}"
        );
    }

    #[test]
    fn the_bar_keeps_the_description_while_an_argument_is_typed_and_the_status_line_shows_it() {
        let mut presenter = typed("units delete VAS", true);
        assert_eq!(
            bar(&mut presenter, 128, 30),
            listed_description("units delete")
        );
        // The test palette holds no Units, so the Argument resolves to its refusal, still on the
        // status line rather than the bar.
        let status = status(&mut presenter, 128, 30);
        assert!(
            status.starts_with("[unit]") && status.contains("VAS"),
            "{status}"
        );
    }

    #[test]
    fn the_bar_is_blank_when_nothing_matches() {
        let mut presenter = typed("zzzq", true);
        assert_eq!(bar(&mut presenter, 128, 30), "");
    }

    #[test]
    fn a_description_wider_than_the_bar_is_cut_with_an_ellipsis() {
        let mut presenter = typed("settings general", true);
        let shown = bar(&mut presenter, 30, 24);
        let full = listed_description("settings general");
        assert!(shown.ends_with('\u{2026}'), "{shown}");
        assert!(
            full.starts_with(shown.trim_end_matches('\u{2026}')),
            "{shown}"
        );
        assert_eq!(
            shown.chars().count(),
            usize::from(30 - 2 * SIDE_MARGIN - 2),
            "{shown}"
        );
    }

    #[test]
    fn the_palette_holds_its_height_as_the_input_filters_to_one_row() {
        /// The row of the palette's bottom border, its `└` at the left edge.
        fn bottom(lines: &[String]) -> usize {
            lines
                .iter()
                .rposition(|line| line.chars().nth(4) == Some('\u{2514}'))
                .expect("the bottom border is drawn")
        }
        let config = KeyBindingConfig::default();
        let mut presenter = typed("", true);
        let total = presenter
            .view_model(
                &lib_shell::palette::palette_keymap(&config),
                &lib_shell::dialog_keymap(&config),
            )
            .expect("open")
            .match_count;
        assert!(total >= 128, "{total}");
        let at_rest = bottom(&drawn(&mut presenter, 128, 30));

        let mut presenter = typed("settings general", true);
        let one_row = presenter
            .view_model(
                &lib_shell::palette::palette_keymap(&config),
                &lib_shell::dialog_keymap(&config),
            )
            .expect("open")
            .match_count;
        assert_eq!(one_row, 1);
        let one = bottom(&drawn(&mut presenter, 128, 30));

        assert_eq!((at_rest, one), (27, 27));
    }
}
