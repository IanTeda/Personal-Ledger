//! The command palette (`:`), on `lib-shell`'s `PalettePresenter` over the shared keymaps
//! (ADR-0065, `docs/ux/tui-mockups/08-command-palette/README.md`). The Presenter holds the input,
//! matching, ranking, completion, the history and the window onto the rows; this module only lists
//! the Commands with what the TUI can run now and draws the view model.
//!
//! The listing is the whole Command set, as the Desktop's is: the global keymap's, `lib-settings`'
//! page and Colour Commands, then every module keymap's, each under its `docs/commands.md` group.
//! What the TUI hasn't built is listed [`Unavailable::NotYetBuilt`], and running one shows where it
//! will be ([`placeholder`]), so the listing never depends on which Views the TUI hosts.

use std::collections::HashSet;

use lib_core::configuration::KeyBindingConfig;
use lib_settings::SettingsPage as Page;
use lib_settings::{SettingsFrameEvent, keymap as settings_keymap};
use lib_shell::palette::{PaletteCommand, PalettePresenter};
use lib_shell::{
    CommandGroup, Destination, DialogCommand, NotYetBuiltViewModel, Noun, PaletteEffect,
    PaletteEntry, PaletteEntryRow, PaletteRow, PaletteViewModel, ShellCommand, Unavailable,
    build_entries, fit_name_column,
};
use lib_viper::keymap::{KeyBound, Keymap, Palette};
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState},
};

use crate::colours::Colours;
use crate::popup::REFERENCE_TERMINAL_WIDTH;

/// Where a module Command acts, as the Desktop names its pages: a Settings page, a screen, or a
/// screen no Client has built yet.
pub(crate) type ModulePage = lib_shell::ActiveView<Page>;

/// What a palette Command the global keymap doesn't hold runs in the TUI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TuiCommand {
    /// `:settings <page>`.
    OpenSettingsPage(Page),
    /// `:colour-theme` or `:colour-appearance`, by its keymap command.
    Colour(&'static str),
    /// A module keymap's Command, by its keymap command, on `page`.
    Module {
        page: ModulePage,
        command: &'static str,
    },
}

/// The effect each palette entry carries.
pub(crate) type Effect = PaletteEffect<Page, TuiCommand>;

/// The palette's Presenter as the Shell holds it.
pub(crate) type Presenter = PalettePresenter<Effect>;

/// Every Command the palette lists under `config`, in `docs/commands.md`'s group order, each
/// Unavailable as `ledger_open` and what the TUI has built say.
pub(crate) fn entries(config: &KeyBindingConfig, ledger_open: bool) -> Vec<PaletteEntry<Effect>> {
    let mut listings = global_listings(config);
    listings.extend(settings_listings(config));
    listings.extend(module_listings(config));
    build_entries(
        listings.iter().map(|listing| {
            (
                listing.group,
                [(
                    KeyBound {
                        command: listing.command,
                        chord: &listing.chord,
                        palette: listing.palette,
                    },
                    listing.effect,
                )],
            )
        }),
        |effect: &Effect| unavailable(effect, ledger_open),
    )
}

/// Why `effect` can't run in the TUI now: not yet built, whether or not a Ledger is open, else
/// needing a Ledger with none open.
pub(crate) fn unavailable(effect: &Effect, ledger_open: bool) -> Option<Unavailable> {
    if !built(effect) {
        Some(Unavailable::NotYetBuilt)
    } else if needs_ledger(effect) && !ledger_open {
        Some(Unavailable::NoOpenLedger)
    } else {
        None
    }
}

/// Whether the TUI runs `effect`: the Ledger, Help and Toasts Commands, the jumps to the screens it
/// draws, every Settings page, the Units Commands and the Sync server and Backups keys it had
/// before (#898). Everything else waits for the TUI's redesign (#805).
fn built(effect: &Effect) -> bool {
    match effect {
        PaletteEffect::Shell(ShellCommand::Jump(noun)) => matches!(
            noun,
            Noun::Dashboard | Noun::Settings | Noun::Accounts | Noun::Categories
        ),
        // The TUI has no sidebar.
        PaletteEffect::Shell(ShellCommand::ToggleRail) => false,
        PaletteEffect::Shell(_) => true,
        PaletteEffect::Client { effect, .. } => match effect {
            TuiCommand::OpenSettingsPage(_) => true,
            TuiCommand::Colour(_) => false,
            TuiCommand::Module {
                page: lib_shell::ActiveView::Settings(Page::Units),
                ..
            } => true,
            TuiCommand::Module {
                page: lib_shell::ActiveView::Settings(Page::SyncServer),
                command,
            } => [settings_keymap::SYNC_NOW, settings_keymap::EDIT_SYNC_SERVER].contains(command),
            TuiCommand::Module {
                page: lib_shell::ActiveView::Settings(Page::Backups),
                command,
            } => [
                settings_keymap::BACKUP_NOW,
                settings_keymap::EXPORT_LEDGER,
                settings_keymap::EDIT_GIT,
            ]
            .contains(command),
            TuiCommand::Module { .. } => false,
        },
    }
}

/// Whether `effect` needs an Open Ledger, as `docs/commands.md`'s Ledger column says.
fn needs_ledger(effect: &Effect) -> bool {
    match effect {
        // The Dashboard reads the Ledger, though its `g d` jump shows the empty Shell without one.
        PaletteEffect::Shell(ShellCommand::Close | ShellCommand::Jump(Noun::Dashboard)) => true,
        PaletteEffect::Shell(ShellCommand::Jump(noun)) => noun.needs_ledger(),
        PaletteEffect::Shell(_) => false,
        PaletteEffect::Client { effect, .. } => match effect {
            TuiCommand::OpenSettingsPage(page)
            | TuiCommand::Module {
                page: lib_shell::ActiveView::Settings(page),
                ..
            } => page.needs_ledger(),
            TuiCommand::Module { .. } => true,
            TuiCommand::Colour(_) => false,
        },
    }
}

/// The screen a Command not yet built belongs to, when it belongs to one: its jump's Noun, or the
/// screen its module keymap acts on. `None` for one on a Settings page or the Shell's own, which
/// the "not yet built" Dialog shows over the View instead.
pub(crate) fn placeholder(effect: &Effect) -> Option<Noun> {
    match effect {
        PaletteEffect::Shell(ShellCommand::Jump(noun)) => Some(*noun),
        PaletteEffect::Client {
            effect: TuiCommand::Module { page, .. },
            ..
        } => match page {
            lib_shell::ActiveView::Settings(_) => None,
            page => Some(page.noun()),
        },
        _ => None,
    }
}

/// One listed Command before `build_entries` builds its entry.
#[derive(Debug, Clone)]
struct Listing {
    group: CommandGroup,
    command: &'static str,
    chord: String,
    palette: Palette,
    effect: Effect,
}

/// The global keymap's listed Commands, each under its group.
fn global_listings(config: &KeyBindingConfig) -> Vec<Listing> {
    let keymap = lib_shell::global_keymap(config);
    keymap
        .bindings()
        .filter(|bound| matches!(bound.palette, Palette::Listed { .. }))
        .filter_map(|bound| {
            let command = keymap.event_for(bound.command)?;
            Some(Listing {
                group: global_group(command),
                command: bound.command,
                chord: bound.chord.to_string(),
                palette: bound.palette,
                effect: PaletteEffect::Shell(command),
            })
        })
        .collect()
}

/// `:settings <page>` for each Settings page, and the Colour Commands.
fn settings_listings(config: &KeyBindingConfig) -> Vec<Listing> {
    let pages = settings_keymap::settings_page_keymap(config);
    let colour = settings_keymap::colour_keymap(config);
    let page_listings = pages.bindings().filter_map(|bound| {
        let SettingsFrameEvent::OpenPage(page) = pages.event_for(bound.command)? else {
            return None;
        };
        Some(Listing {
            group: CommandGroup::Settings,
            command: bound.command,
            chord: bound.chord.to_string(),
            palette: bound.palette,
            effect: PaletteEffect::Client {
                destination: Some(Destination::Settings(page)),
                effect: TuiCommand::OpenSettingsPage(page),
            },
        })
    });
    let colour_listings = colour.bindings().map(|bound| Listing {
        group: CommandGroup::Colour,
        command: bound.command,
        chord: bound.chord.to_string(),
        palette: bound.palette,
        effect: PaletteEffect::Client {
            destination: Some(Destination::Settings(Page::Display)),
            effect: TuiCommand::Colour(bound.command),
        },
    });
    page_listings.chain(colour_listings).collect()
}

/// A keymap binding's command name, chord and palette entry, owned so keymaps of different
/// events list alike.
type Binding = (&'static str, String, Palette);

/// A keymap's bindings, owned, so keymaps of different events list alike.
fn bindings_of<E: Clone>(keymap: &Keymap<E>) -> Vec<Binding> {
    keymap
        .bindings()
        .map(|bound| (bound.command, bound.chord.to_string(), bound.palette))
        .collect()
}

/// Every module page with its keys, as the Desktop lists them (`docs/commands.md`).
fn module_pages(config: &KeyBindingConfig) -> Vec<(ModulePage, Vec<Binding>)> {
    use lib_shell::ActiveView as View;
    vec![
        (
            View::Placeholder(Noun::BalanceChecks),
            bindings_of(&lib_balance_checks::keymap::balance_checks_page_keymap(
                config,
            )),
        ),
        (
            View::Settings(Page::Accounts),
            bindings_of(&lib_accounts::keymap::accounts_page_keymap(config)),
        ),
        (
            View::Bills,
            bindings_of(&lib_bills::keymap::bills_page_keymap(config)),
        ),
        (
            View::Budgets,
            bindings_of(&lib_budgets::keymap::budgets_page_keymap(config)),
        ),
        (
            View::Settings(Page::Categories),
            bindings_of(&lib_categories::keymap::categories_page_keymap(config)),
        ),
        (
            View::Documents,
            bindings_of(&lib_documents::keymap::documents_page_keymap(config)),
        ),
        (
            View::Settings(Page::Documents),
            bindings_of(&lib_documents::keymap::document_types_page_keymap(config)),
        ),
        (
            View::Settings(Page::Institutions),
            bindings_of(&lib_institutions::keymap::institutions_page_keymap(config)),
        ),
        (
            View::Settings(Page::Inventory),
            bindings_of(&lib_inventory::keymap::inventory_page_keymap(config)),
        ),
        (
            View::Settings(Page::Payees),
            bindings_of(&lib_payees::keymap::payees_page_keymap(config)),
        ),
        (
            View::Settings(Page::Tags),
            bindings_of(&lib_tags::keymap::tags_page_keymap(config)),
        ),
        (
            View::Settings(Page::Logs),
            bindings_of(&settings_keymap::logs_keymap(config)),
        ),
        (
            View::Settings(Page::SyncServer),
            bindings_of(&settings_keymap::sync_server_keymap(config)),
        ),
        (
            View::Settings(Page::Backups),
            bindings_of(&settings_keymap::backups_keymap(config)),
        ),
        (
            View::Transactions,
            bindings_of(&lib_transactions::keymap::transactions_page_keymap(config)),
        ),
        (
            View::Settings(Page::Units),
            bindings_of(&lib_units::keymap::units_page_keymap(config)),
        ),
    ]
}

/// Each module page's listed Commands, once each, grouped by [`page_group`].
fn module_listings(config: &KeyBindingConfig) -> Vec<Listing> {
    let mut listings = Vec::new();
    for (page, keys) in module_pages(config) {
        let mut listed: HashSet<&'static str> = HashSet::new();
        for (command, chord, palette) in keys {
            let Palette::Listed { name, .. } = palette else {
                continue;
            };
            if !listed.insert(name) {
                continue;
            }
            listings.push(Listing {
                group: page_group(page),
                command,
                chord,
                palette,
                effect: PaletteEffect::Client {
                    destination: Some(page.destination()),
                    effect: TuiCommand::Module { page, command },
                },
            });
        }
    }
    listings
}

fn global_group(command: ShellCommand) -> CommandGroup {
    match command {
        ShellCommand::Jump(noun) => noun_group(noun),
        ShellCommand::Open | ShellCommand::New | ShellCommand::Close | ShellCommand::Exit => {
            CommandGroup::Ledger
        }
        ShellCommand::ToastHistory | ShellCommand::ToastsToggle | ShellCommand::ToastsTest => {
            CommandGroup::Toasts
        }
        _ => CommandGroup::Navigation,
    }
}

fn noun_group(noun: Noun) -> CommandGroup {
    match noun {
        Noun::Dashboard
        | Noun::Notifications
        | Noun::Cash
        | Noun::Loans
        | Noun::CreditCards
        | Noun::Investments => CommandGroup::Screens,
        Noun::Transactions => CommandGroup::Transactions,
        Noun::Documents => CommandGroup::Documents,
        Noun::Inventory => CommandGroup::Inventory,
        Noun::Bills => CommandGroup::Bills,
        Noun::Budgets => CommandGroup::Budgets,
        Noun::Reports => CommandGroup::Reports,
        Noun::Settings => CommandGroup::Settings,
        Noun::Accounts => CommandGroup::Accounts,
        Noun::Categories => CommandGroup::Categories,
        Noun::Tags => CommandGroup::Tags,
        Noun::Payees => CommandGroup::Payees,
        Noun::BalanceChecks => CommandGroup::BalanceChecks,
    }
}

/// The group a page's Commands sit under: its module's, and the This device and info pages under
/// Settings.
fn page_group(page: ModulePage) -> CommandGroup {
    use lib_shell::ActiveView as View;
    match page {
        View::Settings(Page::Units) => CommandGroup::Units,
        View::Settings(Page::Institutions) => CommandGroup::Institutions,
        View::Settings(Page::Accounts) => CommandGroup::Accounts,
        View::Settings(Page::Categories) => CommandGroup::Categories,
        View::Settings(Page::Tags) => CommandGroup::Tags,
        View::Settings(Page::Payees) => CommandGroup::Payees,
        View::Settings(_) => CommandGroup::Settings,
        page => noun_group(page.noun()),
    }
}

/// Fraction of [`REFERENCE_TERMINAL_WIDTH`] the palette takes, as the command popup did (§3a).
const WIDTH_PERCENT: u32 = 78;

/// The palette's width in cells: fixed against the reference width, so only a narrower terminal
/// shrinks it.
const WIDTH: u16 = ((REFERENCE_TERMINAL_WIDTH as u32 * WIDTH_PERCENT) / 100) as u16;

/// Rows inside the border that are not Command rows: the prompt, its rule, the status line's rule,
/// the status line and the "N more below" line's place.
const CHROME_ROWS: u16 = 5;

/// Cells between the name, key and description columns.
const COLUMN_GAP: usize = 2;

const ELLIPSIS: char = '\u{2026}';

/// Draws the open palette over `area`, the whole frame, telling the Presenter how many rows fit
/// first so the window it returns is the one drawn. Nothing while it is closed.
pub(crate) fn render(
    frame: &mut Frame<'_>,
    area: Rect,
    presenter: &mut Presenter,
    keymap: &Keymap<PaletteCommand>,
    dialog_keymap: &Keymap<DialogCommand>,
    c: &Colours,
) {
    let (x, y, width, max_height) = placement(area);
    presenter.set_capacity(usize::from(
        max_height.saturating_sub(2 + CHROME_ROWS).max(1),
    ));
    let Some(model) = presenter.view_model(keymap, dialog_keymap) else {
        return;
    };
    let visible = model.visible_rows();
    let more = u16::from(model.more_below > 0);
    let body_height = u16::try_from(visible.len()).unwrap_or(u16::MAX);
    let height = (2 + CHROME_ROWS - 1 + more + body_height).min(max_height);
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
            Constraint::Length(more),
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
    frame.render_widget(status_line(&model, selected_cut, c), layout[5]);
}

/// The palette's left edge, top, width and tallest height: centred, anchored a sixth of the way
/// down, and never over the hint bar.
fn placement(area: Rect) -> (u16, u16, u16, u16) {
    let width = WIDTH.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + (area.height / 6).max(1);
    let available = area.height.saturating_sub(y - area.y);
    (x, y, width, available.saturating_sub(2).max(1))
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
    let name_column = fit_name_column(
        visible.iter().filter_map(|row| match row {
            PaletteRow::Entry(entry) => Some(entry.signature.chars().count() + 1),
            PaletteRow::Header(_) => None,
        }),
        row_width / 2,
    );
    let key_column = visible
        .iter()
        .filter_map(|row| match row {
            PaletteRow::Entry(entry) => Some(entry.key.chars().count()),
            PaletteRow::Header(_) => None,
        })
        .max()
        .unwrap_or(0);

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

    let full = format!(":{}", entry.signature);
    let cut = full.chars().count() > name_column;
    let shown: String = if cut {
        full.chars()
            .take(name_column.saturating_sub(1))
            .chain(std::iter::once(ELLIPSIS))
            .collect()
    } else {
        full
    };
    // The name is the signature up to its first placeholder; the rest is drawn muted.
    let name_cells = 1 + entry.name.chars().count();
    let mut spans = Vec::new();
    let name_part: String = shown.chars().take(name_cells).collect();
    let rest: String = shown.chars().skip(name_cells).collect();
    match entry.matched.clone().filter(|_| !unavailable) {
        Some(range) if range.end < name_part.len() => {
            let (start, end) = (range.start + 1, range.end + 1);
            spans.push(Span::styled(name_part[..start].to_string(), text_style));
            spans.push(Span::styled(
                name_part[start..end].to_string(),
                base.patch(c.accent()).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(name_part[end..].to_string(), text_style));
        }
        _ => spans.push(Span::styled(name_part, text_style)),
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
    if text.chars().count() <= width {
        return pad(text, width);
    }
    text.chars()
        .take(width.saturating_sub(1))
        .chain(std::iter::once(ELLIPSIS))
        .collect()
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
    let viewport = model.window.len();
    // A content length one past the last top makes ratatui's thumb the window's share of the rows.
    let mut state = ScrollbarState::new(model.rows.len().saturating_sub(viewport) + 1)
        .position(model.window.start)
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
    let select = (
        format!("{}/{}", keys.step_previous, keys.step_next),
        crate::msg::tui_palette_hint_select(),
    );
    let complete = (
        keys.complete.clone(),
        crate::msg::tui_palette_hint_complete(),
    );
    let run = (keys.run.clone(), crate::msg::tui_palette_hint_run());
    let history = (keys.history.clone(), crate::msg::tui_palette_hint_history());
    let close = (keys.close.clone(), crate::msg::tui_palette_hint_close());
    let status = model.status(selected_cut);
    let hints = match &status {
        // An Unavailable row neither completes nor runs.
        Some(_) if model.selected_unavailable().is_some() => vec![select, history, close],
        Some(_) => vec![complete, run, close],
        None => vec![select, complete, run, history, close],
    };
    let mut spans = Vec::new();
    if let Some(status) = status {
        spans.push(Span::raw(status));
        spans.push(Span::raw("  "));
    }
    for (index, (key, label)) in hints.into_iter().enumerate() {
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
    use super::*;

    fn named(name: &str, ledger_open: bool) -> Option<PaletteEntry<Effect>> {
        entries(&KeyBindingConfig::default(), ledger_open)
            .into_iter()
            .find(|entry| entry.name == name)
    }

    #[test]
    fn every_command_is_listed_once() {
        let entries = entries(&KeyBindingConfig::default(), true);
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
            "sync-server sync",
            "backups create",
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
    fn a_command_needing_a_ledger_is_unavailable_with_none_open() {
        for name in ["close", "dashboard", "settings ledger", "units new"] {
            let entry = named(name, false).expect("listed");
            assert_eq!(entry.unavailable, Some(Unavailable::NoOpenLedger), "{name}");
        }
        for name in [
            "open",
            "new",
            "exit",
            "help",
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
        assert_eq!(placeholder(&effect("budgets new")), Some(Noun::Budgets));
        assert_eq!(placeholder(&effect("bills")), Some(Noun::Bills));
        assert_eq!(placeholder(&effect("logs clear")), None);
        assert_eq!(placeholder(&effect("accounts new")), None);
    }
}
