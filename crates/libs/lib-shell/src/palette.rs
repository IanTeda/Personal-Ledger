//! The command palette's Presenter (#1063): the `:` window listing every Command, held by the
//! Shell's Presenter. It holds the input, the selection, matching and ranking, the group-headed
//! resting list, completion and the history with its walk. The history outlives each palette
//! session, so the Presenter lives as long as the Shell and only the session opens and closes.
//!
//! The Client hands the Presenter one [`PaletteEntry`] per Command, its effect included, rebuilt
//! when `[keybindings]` change, and the Presenter returns the one chosen on select ([`PaletteRun`]).
//! The Shell's Presenter runs it: its own effects itself, and a Client's ([`PaletteEffect::Client`])
//! through the root Router, since the registry names the Client's pages and modules, which the
//! Shell may not depend on.
//!
//! Its keys are the Dialog keymap's, though the palette is not a Dialog: select next and previous
//! move the selection, next field completes the selected name, select runs it and back closes.
//! [`HISTORY_BACK`] is the one key of its own. A Dialog command the palette has no use for (submit,
//! previous field) does nothing, and a key neither binds is no key of the palette's.
//!
//! A Command listed with Arguments ([`Argument`]) is drawn as its signature, the name then each
//! placeholder (`accounts delete [account]`). The palette's status line, the footer under the rows,
//! shows one thing at a time ([`PaletteViewModel::status`]): the resolved Argument once the input
//! names such a Command, then the selected row's signature in full where the Client cut it, else
//! the keys. The Client decides the cut, since only it can measure text ([`fit_name_column`]).
//!
//! The input is a single-line [`TextField`] (ADR-0063): the Client sends it typing, the clipboard,
//! the caret and word keys and the mouse as [`TextEdit`]s ([`PalettePresenter::edit`]), a list
//! step's letter included, before it offers the palette the key.
//!
//! The Client hands the palette its [`Availability`] once, as it builds it
//! ([`PalettePresenter::new`]): its own not-yet-built answer, the Ledger rule and the screens it
//! draws a placeholder for. Then it hands its
//! [`Listing`]s (ADR-0065): each keymap's listed bindings under their [`CommandGroup`], the global
//! keymap's from [`global_listings`] alike in both Clients, with whether a Ledger is open, again on
//! change (a Ledger opening or closing, a rebind). The palette builds its entries from them in one
//! order: a binding marked not yet built, then a Command the Client hasn't built, is
//! [`Unavailable::NotYetBuilt`] whatever the Ledger; then one needing a Ledger with none open is
//! [`Unavailable::NoOpenLedger`]. Every key and run acts on one answer, its [`Verdict`]
//! ([`PalettePresenter::verdict`], [`PalettePresenter::module_key_verdict`], and the
//! [`PaletteRun`] select returns carries its own), so they agree: run it, refuse it with no Ledger
//! open, show the placeholder of a screen the Client draws one for, or open the "not yet built"
//! Dialog. An Unavailable row is listed and selectable, its reason first on the status line. Select
//! on one needing a Ledger does nothing; on one not yet built it runs, for the Shell to show where
//! it will be. A Command's aliases match and run it but are never rows of their own.
//!
//! The Client says how many rows it can show ([`PalettePresenter::set_capacity`]), and the view
//! model holds the window onto them that follows the selection: the rows in view, the only ones it
//! builds, how many Commands are below it and the scroll bar's [`Thumb`]. The input is matched
//! once per change to its text, not per keystroke or render.
//!
//! An Argument that names a record (`accounts delete Home Loan`, [`Argument::record`]) reads its
//! kind's names through the [`PaletteRecords`] port the Client hands over
//! ([`PalettePresenter::set_records`]). Tab completes it to the first name, in name order, that it
//! begins; select needs a name exactly, ignoring case, and runs with the record's id
//! ([`ArgumentValue::Record`]), refusing a name that matches none on the status line (ADR-0065's
//! second amendment). A name with spaces before another Argument is quoted, `tags merge "Work
//! trip" Travel`, and the split honours the quotes.

use std::collections::HashSet;
use std::fmt;
use std::ops::Range;
use std::rc::Rc;

use lib_core::RowID;
use lib_core::configuration::KeyBindingConfig;
use lib_list_cursor::Step;
use lib_locale::msg;
use lib_viper::keymap::{
    Argument, ArgumentValue, BACK, Binding, KeyBound, Keymap, NEXT_FIELD, PageBinding, Palette,
    RecordKind, SELECT, SELECT_NEXT, SELECT_PREVIOUS,
};
use lib_viper::text_field::{TextEdit, TextField};
use lib_viper::view::TextFieldView;

use crate::client_command::ClientCommand;
use crate::dialog::DialogCommand;
use crate::keymap::ShellCommand;
use crate::navigation::{ActiveView, Noun};
use crate::protocols::PaletteRecords;

/// Walks back through the Commands run before, newest first.
pub const HISTORY_BACK: &str = "history_back";

/// A key the palette binds beside the Dialog keymap's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCommand {
    HistoryBack,
}

/// The palette's own commands with their default keys.
pub const PALETTE_BINDINGS: &[Binding<PaletteCommand>] = &[Binding::hidden(
    HISTORY_BACK,
    "ctrl+r",
    PaletteCommand::HistoryBack,
)];

/// The palette's own keymap under `config`'s overrides.
pub fn palette_keymap(config: &KeyBindingConfig) -> Keymap<PaletteCommand> {
    Keymap::new(PALETTE_BINDINGS, config)
}

/// Why a listed Command can't run now. A new reason is a new variant, so both Clients word it
/// alike; any other state a Command can't act in is a Refusal when it runs (`GLOSSARY.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    /// It needs an Open Ledger and none is open.
    NoOpenLedger,
    /// This Client hasn't built what it does.
    NotYetBuilt,
}

impl Unavailable {
    /// The reason in the Locale in effect, as the status line gives it.
    pub fn reason(self) -> String {
        match self {
            Self::NoOpenLedger => msg::palette_unavailable_no_open_ledger(),
            Self::NotYetBuilt => msg::palette_unavailable_not_yet_built(),
        }
    }
}

/// The palette's groups, one per table of `docs/commands.md` and declared in its order, which the
/// resting list follows (`Ord`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CommandGroup {
    Ledger,
    /// Navigation and Help.
    Navigation,
    Toasts,
    /// The Dashboard and the screens not yet built.
    Screens,
    Settings,
    Colour,
    Accounts,
    Institutions,
    Units,
    Categories,
    Tags,
    Payees,
    /// Transactions and Import.
    Transactions,
    BalanceChecks,
    Bills,
    Budgets,
    Documents,
    Inventory,
    Reports,
}

impl CommandGroup {
    /// The group's header in the Locale in effect, in sentence case.
    pub fn header(self) -> String {
        match self {
            Self::Ledger => msg::palette_group_ledger(),
            Self::Navigation => msg::palette_group_navigation(),
            Self::Toasts => msg::palette_group_toasts(),
            Self::Screens => msg::palette_group_screens(),
            Self::Settings => msg::palette_group_settings(),
            Self::Colour => msg::palette_group_colour(),
            Self::Accounts => msg::palette_group_accounts(),
            Self::Institutions => msg::palette_group_institutions(),
            Self::Units => msg::palette_group_units(),
            Self::Categories => msg::palette_group_categories(),
            Self::Tags => msg::palette_group_tags(),
            Self::Payees => msg::palette_group_payees(),
            Self::Transactions => msg::palette_group_transactions(),
            Self::BalanceChecks => msg::palette_group_balance_checks(),
            Self::Bills => msg::palette_group_bills(),
            Self::Budgets => msg::palette_group_budgets(),
            Self::Documents => msg::palette_group_documents(),
            Self::Inventory => msg::palette_group_inventory(),
            Self::Reports => msg::palette_group_reports(),
        }
    }

    /// The group a global keymap's Command sits under: the Ledger's, the Toasts', its noun's for a
    /// jump, else Navigation and Help.
    pub fn of_command(command: ShellCommand) -> Self {
        match command {
            ShellCommand::Jump(noun) => Self::of_noun(noun),
            ShellCommand::Open | ShellCommand::New | ShellCommand::Close | ShellCommand::Exit => {
                Self::Ledger
            }
            ShellCommand::ToastHistory | ShellCommand::ToastsToggle | ShellCommand::ToastsTest => {
                Self::Toasts
            }
            _ => Self::Navigation,
        }
    }

    /// The group a noun's Commands sit under: its own, or Screens for the Dashboard and the
    /// screens with no group of their own.
    pub fn of_noun(noun: Noun) -> Self {
        match noun {
            Noun::Dashboard
            | Noun::Notifications
            | Noun::Cash
            | Noun::Loans
            | Noun::CreditCards
            | Noun::Investments => Self::Screens,
            Noun::Transactions => Self::Transactions,
            Noun::Documents => Self::Documents,
            Noun::Inventory => Self::Inventory,
            Noun::Bills => Self::Bills,
            Noun::Budgets => Self::Budgets,
            Noun::Reports => Self::Reports,
            Noun::Settings => Self::Settings,
            Noun::Accounts => Self::Accounts,
            Noun::Categories => Self::Categories,
            Noun::Tags => Self::Tags,
            Noun::Payees => Self::Payees,
            Noun::BalanceChecks => Self::BalanceChecks,
        }
    }

    /// The group a page's Commands sit under: its noun's, the Import's being Transactions'. A
    /// Settings page's is `settings_group`'s answer, since the Settings pages are the Client's (a
    /// page that is a module's View sits with that module, the rest under Settings).
    pub fn of_view<P>(view: ActiveView<P>, settings_group: impl FnOnce(P) -> Self) -> Self {
        match view {
            ActiveView::Settings(page) => settings_group(page),
            view => Self::of_noun(view.noun()),
        }
    }
}

/// One Command a keymap lists, before the palette builds its entry: its group, the page
/// binding it lists (its command, live chord, palette listing and not-yet-built mark) and the
/// effect it runs. Both Clients list the global keymap's alike ([`global_listings`]) and their own
/// pages' beside them.
#[derive(Debug, Clone)]
pub struct Listing<E> {
    pub group: CommandGroup,
    pub binding: PageBinding,
    pub effect: E,
}

impl<E> Listing<E> {
    /// The listing of one keymap binding, under `group`, running `effect`: the one constructor
    /// both Clients and the Shell build a listing through.
    pub fn of(bound: KeyBound<'_>, group: CommandGroup, effect: E) -> Self {
        Self {
            group,
            binding: bound.into(),
            effect,
        }
    }

    /// The same listing with its effect as `f` makes it, for a Client wrapping the Shell's
    /// Command in its own effect.
    pub fn map_effect<F>(self, f: impl FnOnce(E) -> F) -> Listing<F> {
        Listing {
            group: self.group,
            binding: self.binding,
            effect: f(self.effect),
        }
    }
}

/// The Commands the Shell's global keymap lists under `config`, each under its group
/// ([`CommandGroup::of_command`]) and running its [`ShellCommand`].
pub fn global_listings(config: &KeyBindingConfig) -> Vec<Listing<ShellCommand>> {
    let keymap = crate::keymap::global_keymap(config);
    keymap
        .bindings()
        .filter(|bound| matches!(bound.palette, Palette::Listed { .. }))
        .filter_map(|bound| {
            let command = keymap.event_for(bound.command)?;
            Some(Listing::of(
                bound,
                CommandGroup::of_command(command),
                command,
            ))
        })
        .collect()
}

/// The Commands one module page lists from `bindings`, its keymaps' bindings in binding order, for
/// both Clients alike: each palette name once, by its first binding (a tab's keymap and the page's
/// can list one name twice), each running [`ClientCommand::Module`] on `page` once its
/// destination shows, keeping its binding's not-yet-built mark, under the page's group
/// ([`CommandGroup::of_view`], a Settings page's by `settings_group`).
pub fn page_listings<P: Copy>(
    page: ActiveView<P>,
    bindings: &[PageBinding],
    settings_group: impl Fn(P) -> CommandGroup,
) -> Vec<Listing<PaletteEffect<P, ClientCommand<P>>>> {
    let group = CommandGroup::of_view(page, settings_group);
    let mut listed: HashSet<&'static str> = HashSet::new();
    bindings
        .iter()
        .filter(|binding| match binding.palette {
            Palette::Listed { name, .. } => listed.insert(name),
            Palette::Hidden => false,
        })
        .map(|binding| {
            Listing::of(
                binding.as_bound(),
                group,
                ClientCommand::Module {
                    page,
                    command: binding.command,
                }
                .palette_effect(),
            )
        })
        .collect()
}

/// What a palette is built with ([`PalettePresenter::new`]) to answer why a Command can't run:
/// `not_yet_built`, the Client's answer for what it has no run for, `needs_ledger`, the Ledger
/// rule (`lib_commands::needs_ledger` for both Clients), and `placeholder`, whether the Client
/// draws a placeholder for a screen, where a Command not yet built that shows that screen goes
/// ([`Verdict::Placeholder`]). Plain `fn`s, so the palette holds no Client state and the order
/// they are asked in is the palette's alone ([`unavailable_of`]).
pub struct Availability<E> {
    pub not_yet_built: fn(&E) -> bool,
    pub needs_ledger: fn(&E) -> bool,
    pub placeholder: fn(Noun) -> bool,
}

/// Hand-written because a derive would ask `E: Clone`, which `fn` pointers don't need.
impl<E> Clone for Availability<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E> Copy for Availability<E> {}

impl<E> fmt::Debug for Availability<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Availability").finish_non_exhaustive()
    }
}

/// Why the Command `binding` lists, running `effect`, can't run now: the one formula every entry
/// and every unlisted key is answered by, in the one order both Clients share. A binding marked
/// not yet built is [`Unavailable::NotYetBuilt`] whatever else holds; then an effect the Client
/// hasn't built, whether or not a Ledger is open; then one needing a Ledger with none open,
/// [`Unavailable::NoOpenLedger`].
fn unavailable_of<E>(
    binding: &PageBinding,
    effect: &E,
    availability: Availability<E>,
    ledger_open: bool,
) -> Option<Unavailable> {
    if binding.not_yet_built || (availability.not_yet_built)(effect) {
        Some(Unavailable::NotYetBuilt)
    } else if !ledger_open && (availability.needs_ledger)(effect) {
        Some(Unavailable::NoOpenLedger)
    } else {
        None
    }
}

/// The palette's entries from `listings`, in group order and otherwise in the order given: the
/// resting list's order, and the order ties fall back to once ranked. A hidden binding is left
/// out; a listed one keeps its live chord as its key, its Arguments and its aliases, and is
/// Unavailable as [`unavailable_of`] answers under `availability` and `ledger_open`.
fn list_entries<E: Clone>(
    listings: &[Listing<E>],
    availability: Availability<E>,
    ledger_open: bool,
) -> Vec<PaletteEntry<E>> {
    let mut entries: Vec<PaletteEntry<E>> = listings
        .iter()
        .filter_map(|listing| {
            let Palette::Listed {
                name,
                description,
                arguments,
                aliases,
            } = listing.binding.palette
            else {
                return None;
            };
            Some(PaletteEntry {
                name,
                description,
                group: listing.group,
                key: (!listing.binding.chord.is_empty()).then(|| listing.binding.chord.clone()),
                arguments,
                aliases,
                unavailable: unavailable_of(
                    &listing.binding,
                    &listing.effect,
                    availability,
                    ledger_open,
                ),
                effect: listing.effect.clone(),
            })
        })
        .collect();
    entries.sort_by_key(|entry| entry.group);
    entries
}

/// What running a Command does now, the one answer every key and every run acts on
/// ([`PalettePresenter::verdict`]), so a key and Enter on its row agree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Run,
    /// It needs an Open Ledger and none is open.
    Refuse,
    /// The Client hasn't built it and it shows this screen, which the Client draws a placeholder
    /// for: show that.
    Placeholder(Noun),
    /// The Client hasn't built it and has no placeholder for where it shows: open the "not yet
    /// built" Dialog titled `title`, the Command's palette name, else its key.
    NotYetBuilt {
        title: String,
    },
}

/// One Command the palette lists, as the Client hands it over.
#[derive(Debug, Clone)]
pub struct PaletteEntry<E> {
    /// The Command as typed: a stable English id, never translated.
    pub name: &'static str,
    /// The description Message, resolved in the Locale then in effect when `set_listings` takes the listings (at start, as a Ledger opens or closes, and on a rebind).
    pub description: fn() -> String,
    /// The resting list's group the Command sits under, its header resolved in the Locale then in
    /// effect when `set_listings` takes the listings. The Client hands the entries over grouped, in the
    /// order the resting list shows them.
    pub group: CommandGroup,
    /// The key it is bound to now, `None` while unbound.
    pub key: Option<String>,
    /// The Arguments typed after the name (`accounts delete Home Loan`), in order; with none, text
    /// after the name is more of the query.
    pub arguments: &'static [Argument],
    /// Its Command aliases: other names the input matches and runs it by, never listed.
    pub aliases: &'static [&'static str],
    /// Why it can't run now, `None` while it can: it is listed muted, and select does nothing on
    /// one needing a Ledger and shows where one not yet built will be.
    pub unavailable: Option<Unavailable>,
    pub effect: E,
}

/// One row of the palette's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteRow {
    /// A group's header, at rest only.
    Header(String),
    Entry(PaletteEntryRow),
}

/// A Command's row as drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteEntryRow {
    pub name: &'static str,
    /// The name then each Argument's placeholder, `<required>` or `[optional]`, as the Command is
    /// typed: `budgets budget-category [category] [amount]`. Just the name for a Command with none.
    pub signature: String,
    /// The part of `name` the query matched, picked out as drawn; `None` at rest.
    pub matched: Option<Range<usize>>,
    /// The key column: the live key, or an em dash while unbound.
    pub key: String,
    pub description: String,
    pub selected: bool,
    /// Whether the pointer rests on it: true on the one entry row the hover names, false on every
    /// other row, headers and the selected row included.
    pub hovered: bool,
    /// Why it can't run now, for the Client to draw it muted.
    pub unavailable: Option<Unavailable>,
}

impl PaletteEntryRow {
    /// The row as the Command is typed: `:` then [`Self::signature`].
    pub fn typed(&self) -> String {
        format!(":{}", self.signature)
    }

    /// [`Self::matched`] as a byte range of [`Self::typed`]; `None` at rest and while the row is
    /// Unavailable, which picks nothing out.
    pub fn typed_matched(&self) -> Option<Range<usize>> {
        if self.unavailable.is_some() {
            return None;
        }
        self.matched
            .clone()
            .map(|range| range.start + 1..range.end + 1)
    }

    /// The byte end of `:name` in [`Self::typed`], where the muted placeholders begin.
    pub fn typed_name_end(&self) -> usize {
        1 + self.name.len()
    }

    /// Whether a Client shades this row for the hover: the pointer rests on it and it is not the
    /// selected row, which already has its own shade. The selected row under the pointer is not
    /// shaded.
    pub fn shaded(&self) -> bool {
        self.hovered && !self.selected
    }
}

/// A key the status line hints, which each Client draws with its Message and its key from
/// [`PaletteKeys`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteHint {
    /// Select previous and next.
    Select,
    Complete,
    Run,
    History,
    Close,
}

/// The footer's keys, each as bound now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteKeys {
    /// Select previous and next, which step the selection.
    pub step_previous: String,
    pub step_next: String,
    pub complete: String,
    pub run: String,
    pub history: String,
    pub close: String,
}

/// The scroll bar's thumb, as shares of the list's lines (group headers counted): where it starts
/// and how long it is, each from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thumb {
    pub offset: f32,
    pub length: f32,
}

/// The widest name and key over every Command the input lists, in view or not, so a Client sizes
/// its columns from them and they change only when the input does, never as the list scrolls. They
/// are the strings, not counts, so a Client measuring in pixels can read them too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PaletteColumns {
    /// The longest [`PaletteEntryRow::typed`] by characters, `:` included.
    pub widest_typed: String,
    /// Every listed match's [`PaletteEntryRow::typed`], in match order, for a Client that measures
    /// in a proportional font, where the widest by characters need not be the widest drawn.
    pub every_typed: Vec<String>,
    /// The longest key as the key column draws it, an em dash while unbound.
    pub widest_key: String,
}

/// What the palette draws.
#[derive(Debug, Clone, PartialEq)]
pub struct PaletteViewModel {
    /// The input, with its caret and selection.
    pub input: TextFieldView,
    /// The rows in view, the only ones built: each one the input lists while they fit the
    /// Client's capacity. [`Self::visible_rows`] are the ones drawn.
    pub rows: Vec<PaletteRow>,
    /// The rows in view, as a range of `rows`: all of them, since only those are built.
    pub window: Range<usize>,
    /// How many Commands are listed below the window, for the "N more below" line.
    pub more_below: usize,
    /// The scroll bar's thumb, `None` when the list fits.
    pub thumb: Option<Thumb>,
    /// The selected entry's index in `rows`, `None` with nothing selected.
    pub selected_row: Option<usize>,
    /// How many Commands the input matches, of `total`.
    pub match_count: usize,
    pub total: usize,
    pub keys: PaletteKeys,
    /// The widest name and key over every listed match, not only the rows in view.
    pub columns: PaletteColumns,
    /// The selected Command's Arguments resolved, once the input names a Command taking any: each
    /// placeholder with the value typed for it, or its preview where none is typed yet
    /// (`[category] dining · [amount] 300.00`). `None` while the input is still the query.
    pub argument: Option<String>,
}

impl PaletteViewModel {
    /// The rows in view, in order.
    pub fn visible_rows(&self) -> &[PaletteRow] {
        self.rows.get(self.window.clone()).unwrap_or_default()
    }

    /// Why the selected Command can't run now, `None` while it can or nothing is selected.
    pub fn selected_unavailable(&self) -> Option<Unavailable> {
        self.selected_entry()?.unavailable
    }

    /// The selected Command's row, `None` with nothing selected.
    fn selected_entry(&self) -> Option<&PaletteEntryRow> {
        match self.rows.get(self.selected_row?)? {
            PaletteRow::Entry(entry) => Some(entry),
            PaletteRow::Header(_) => None,
        }
    }

    /// The description bar's text: the hovered row's description, else the selected row's, in
    /// full, whatever the row is (an Unavailable one's own too, its reason being on the status
    /// line). `None` with neither, which leaves the bar blank. It never carries the signature, the
    /// resolved Argument or a reason, those stay on [`Self::status`]. Hover never moves the
    /// selection, so [`Self::status`] and [`Self::hints`] still follow the selected row.
    pub fn description(&self) -> Option<&str> {
        self.rows
            .iter()
            .find_map(|row| match row {
                PaletteRow::Entry(entry) if entry.hovered => Some(entry),
                _ => None,
            })
            .or_else(|| self.selected_entry())
            .map(|entry| entry.description.as_str())
    }

    /// What the status line shows in place of the keys, `None` for the keys: an Unavailable
    /// row's reason, else the resolved Argument, else the selected row's signature in full when
    /// `selected_cut` says the Client cut it to fit its name column.
    pub fn status(&self, selected_cut: bool) -> Option<String> {
        if let Some(unavailable) = self.selected_unavailable() {
            return Some(msg::palette_unavailable(&unavailable.reason()));
        }
        if let Some(argument) = &self.argument {
            return Some(argument.clone());
        }
        if !selected_cut {
            return None;
        }
        self.selected_entry().map(|entry| entry.signature.clone())
    }

    /// The keys the status line hints beside [`Self::status`]: every key with no status, else
    /// only those still meaningful beside it. An Unavailable row neither completes nor runs.
    pub fn hints(&self, selected_cut: bool) -> &'static [PaletteHint] {
        use PaletteHint::{Close, Complete, History, Run, Select};
        if self.selected_unavailable().is_some() {
            &[Select, History, Close]
        } else if self.status(selected_cut).is_some() {
            &[Complete, Run, Close]
        } else {
            &[Select, Complete, Run, History, Close]
        }
    }
}

/// The name column's width: the widest of the signatures in view, `widths` as the Client measures
/// them, up to `max` (half the row). A signature wider than the column returned is cut.
pub fn fit_name_column<W: PartialOrd + Copy + Default>(
    widths: impl IntoIterator<Item = W>,
    max: W,
) -> W {
    let widest = widths.into_iter().fold(
        W::default(),
        |widest, width| if width > widest { width } else { widest },
    );
    if widest > max { max } else { widest }
}

/// Where a Client's Command acts: a Noun, or a Settings page `P`, which the Shell shows before the
/// Router acts there, as the Command's key would.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination<P> {
    Noun(Noun),
    Settings(P),
}

/// What a palette Command does, as the Shell's Presenter runs it. The Shell runs its own; a
/// Client's goes to the root Router ([`crate::ShellRouter::run_effect`]) once the Shell has shown
/// its destination. `P` is the Client's Settings page and `E` its own effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteEffect<P, E> {
    /// A Command the global keymap lists: runs as its key does, `:open` and `:new` keeping
    /// Command mode for the file explorer they open.
    Shell(ShellCommand),
    /// The Client's own. One wanting a Ledger with none open is listed [`Unavailable`] rather
    /// than refused when it runs.
    Client {
        destination: Option<Destination<P>>,
        effect: E,
    },
}

impl<P, E> PaletteEffect<P, E> {
    /// The Noun the Command shows: a jump's, or a Client's Command whose destination is a Noun.
    /// `None` for a Settings destination and for any other Shell Command. A Client narrows it to
    /// the screens it draws, or the Shell to the placeholders, to show where a Command not yet
    /// built will be.
    pub fn noun(&self) -> Option<Noun> {
        match self {
            Self::Shell(ShellCommand::Jump(noun))
            | Self::Client {
                destination: Some(Destination::Noun(noun)),
                ..
            } => Some(*noun),
            Self::Shell(_) | Self::Client { .. } => None,
        }
    }
}

/// A Command chosen on select, for the Client to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteRun<E> {
    pub name: &'static str,
    pub effect: E,
    /// A value per Argument typed after a Command that takes any, in order: a record's id for an
    /// Argument naming one, else the text typed. Empty when none was typed, or for a Command
    /// taking none.
    pub arguments: Vec<ArgumentValue>,
    /// What running it does, worked out at select, so a run never asks again. Never
    /// [`Verdict::Refuse`] from select, which does nothing on one needing a Ledger with none open.
    pub verdict: Verdict,
    /// Whether the Shell arrived on the destination for this run, from another View: a Settings
    /// page the run opens is then an arrival, which the frame announces no place for. Set by the
    /// Shell as it runs the Command; `false` as the palette returns it.
    pub arrived: bool,
}

/// What a key did to the palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteOutcome<E> {
    /// Nothing changed.
    Ignored,
    /// The input or the selection changed.
    Changed,
    /// The palette closed and left Command mode: back, or select with nothing matching.
    Closed,
    /// Select on a match: the palette closed, still in Command mode, for the Client to run the
    /// effect, which leaves the mode as it decides (the file explorer stays in it).
    Run(PaletteRun<E>),
}

/// One opening of the palette.
#[derive(Debug)]
struct Session {
    input: TextField,
    /// Index into the matches, clamped there.
    selected: usize,
    /// How far the history walk has gone, `None` before its first step. Any edit changing the
    /// text resets it.
    history_cursor: Option<usize>,
    /// The first row in view, which follows the selection.
    top: usize,
    /// The match position of the Command the pointer rests on, never a group header; `None` while
    /// it rests nowhere. Hover never moves the selection, and any key, text edit or step clears it.
    hovered: Option<usize>,
    /// The wheel's part of a row not yet stepped, signed as [`PalettePresenter::scroll`] takes it,
    /// so a trackpad's small deltas add up to a step. A fresh session starts it at nothing.
    wheel: f32,
    /// The entries the input matches, as indices into them in ranked order. Matched afresh only
    /// when the input's text or the entries change ([`PalettePresenter::rematch`]), so moving the
    /// selection and rendering read them rather than matching again.
    matches: Vec<usize>,
    /// How many times `matches` has been matched afresh, for a test to hold that nothing else does.
    #[cfg(test)]
    rematched: usize,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            input: TextField::single_line(""),
            selected: 0,
            history_cursor: None,
            top: 0,
            hovered: None,
            wheel: 0.0,
            matches: Vec::new(),
            #[cfg(test)]
            rematched: 0,
        }
    }
}

/// What [`PalettePresenter::set_listings`] works out once per entry, so a keystroke and a render
/// don't redo it: the description resolved in the Locale in effect then, the group's header, and
/// the lowercased texts the matching compares against.
#[derive(Debug, Clone)]
struct Indexed {
    signature: String,
    description: String,
    description_lower: String,
    group_header: String,
    group_header_lower: String,
    name: String,
    aliases: Vec<String>,
}

impl Indexed {
    fn of<E>(entry: &PaletteEntry<E>) -> Self {
        let description = (entry.description)();
        let group_header = entry.group.header();
        Self {
            signature: signature(entry.name, entry.arguments),
            description_lower: description.to_lowercase(),
            description,
            group_header_lower: group_header.to_lowercase(),
            group_header,
            name: entry.name.to_lowercase(),
            aliases: entry
                .aliases
                .iter()
                .map(|alias| alias.to_lowercase())
                .collect(),
        }
    }
}

/// [`PalettePresenter::layout`]'s answer.
struct Layout<'a> {
    /// The query, the input before any Argument.
    head: &'a str,
    /// The selected match, clamped to the matches.
    selected: usize,
    /// How many rows every match takes, headers counted.
    len: usize,
    /// The selected match's row, and whether a group header sits right above it.
    selected_row: Option<usize>,
    headed: bool,
    window: Range<usize>,
    thumb: Option<Thumb>,
}

/// The palette's Presenter.
pub struct PalettePresenter<E> {
    /// The Client's not-yet-built answer, the Ledger rule and its placeholders, given once as the
    /// palette is built, which every entry and every unlisted key is answered by.
    availability: Availability<E>,
    /// The screen an effect shows ([`PaletteEffect::noun`]), which a [`Verdict::Placeholder`] reads.
    noun: fn(&E) -> Option<Noun>,
    /// Whether a Ledger was open at the last [`Self::set_listings`], which an unlisted key's
    /// answer reads too.
    ledger_open: bool,
    entries: Vec<PaletteEntry<E>>,
    /// One per entry, in step with `entries`, rebuilt by [`Self::set_listings`].
    indexed: Vec<Indexed>,
    /// The Commands run, as typed, newest first, each once.
    history: Vec<String>,
    session: Option<Session>,
    /// How many rows the Client can show, `None` for every row.
    capacity: Option<usize>,
    /// The open Ledger's records, which a record Argument names; `None` with no Ledger open, when
    /// every name is refused.
    records: Option<Rc<dyn PaletteRecords>>,
}

impl<P, C> PalettePresenter<PaletteEffect<P, C>> {
    /// A palette with no entries yet, answering why an effect can't run now by `availability`,
    /// in [`unavailable_of`]'s order.
    pub fn new(availability: Availability<PaletteEffect<P, C>>) -> Self {
        Self::with_nouns(availability, PaletteEffect::noun)
    }
}

impl<E> PalettePresenter<E> {
    /// [`PalettePresenter::new`] over any effect, reading the screen it shows by `noun`.
    fn with_nouns(availability: Availability<E>, noun: fn(&E) -> Option<Noun>) -> Self {
        Self {
            availability,
            noun,
            ledger_open: false,
            entries: Vec::new(),
            indexed: Vec::new(),
            history: Vec::new(),
            session: None,
            capacity: None,
            records: None,
        }
    }

    /// The Commands the palette lists, in the order it lists them (by group, otherwise as the
    /// listings gave them), each with the `unavailable` `set_listings` gave it. A real read, which
    /// a Client's tests use to see what its palette lists.
    pub fn entries(&self) -> &[PaletteEntry<E>] {
        &self.entries
    }
}

/// Hand-written because the records port is a trait object, which has no `Debug`: it shows as
/// whether one is set.
impl<E: fmt::Debug> fmt::Debug for PalettePresenter<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PalettePresenter")
            .field("ledger_open", &self.ledger_open)
            .field("entries", &self.entries)
            .field("history", &self.history)
            .field("session", &self.session)
            .field("capacity", &self.capacity)
            .field("has_records", &self.records.is_some())
            .finish()
    }
}

impl<E: Clone> PalettePresenter<E> {
    /// Lists `listings` from now on, as `[keybindings]` binds them, each Unavailable as the
    /// binding's mark and the Client's [`Availability`] say with a Ledger open or not (`ledger_open`, kept for
    /// [`Self::verdict`]). The Client calls it at start, as a Ledger opens or closes and on a
    /// rebind. Each entry's description and group are resolved here, once, so a Locale change
    /// shows at the next call.
    pub fn set_listings(&mut self, listings: &[Listing<E>], ledger_open: bool) {
        self.ledger_open = ledger_open;
        let entries = list_entries(listings, self.availability, ledger_open);
        self.indexed = entries.iter().map(Indexed::of).collect();
        self.entries = entries;
        if let Some(session) = self.session.as_mut() {
            session.selected = 0;
        }
        self.unhover();
        self.rematch();
        self.follow_selection();
    }

    /// Reads a record Argument's names through `records` from now on: the open Ledger's, or `None`
    /// with none open. The Client sets it as a Ledger opens or closes.
    pub fn set_records(&mut self, records: Option<Rc<dyn PaletteRecords>>) {
        self.records = records;
    }

    /// Shows at most `rows` rows (group headers counted) from now on, the rest scrolled out of view.
    pub fn set_capacity(&mut self, rows: usize) {
        let capacity = Some(rows.max(1));
        if self.capacity == capacity {
            return;
        }
        self.capacity = capacity;
        self.unhover();
        self.follow_selection();
    }

    /// Opens a fresh session: an empty input, the first Command selected.
    pub fn open(&mut self) {
        self.session = Some(Session::default());
        self.rematch();
    }

    pub fn close(&mut self) {
        self.session = None;
    }

    pub fn is_open(&self) -> bool {
        self.session.is_some()
    }

    /// The Commands run, as typed, newest first.
    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// The held entry listed with `effect`: the one search every answer below reads.
    pub(crate) fn entry(&self, effect: &E) -> Option<&PaletteEntry<E>>
    where
        E: PartialEq,
    {
        self.entries.iter().find(|entry| entry.effect == *effect)
    }

    /// Why the Command running `effect` can't run now, with its title, `None` while it can: the
    /// step under [`Self::verdict`]. An entry listed with `effect` answers with its name and its
    /// reason. With no such entry the key's `binding` answers, by its mark, else the Client's
    /// [`Availability`] under the Ledger as the last listing saw it, titled with its palette name, else its chord.
    /// With neither, `None`.
    pub(crate) fn availability(
        &self,
        effect: &E,
        binding: Option<&PageBinding>,
    ) -> Option<(String, Unavailable)>
    where
        E: PartialEq,
    {
        if let Some(entry) = self.entry(effect) {
            return entry
                .unavailable
                .map(|reason| (entry.name.to_string(), reason));
        }
        let binding = binding?;
        let reason = unavailable_of(binding, effect, self.availability, self.ledger_open)?;
        let title = match binding.palette {
            Palette::Listed { name, .. } => name.to_string(),
            Palette::Hidden => binding.chord.clone(),
        };
        Some((title, reason))
    }

    /// What running the Command `effect` does now, by its key's `binding` where it has one: the
    /// one answer every key and every run acts on, so a key and Enter on its row agree. One not
    /// yet built shows the placeholder of the screen it shows where the Client draws one, else
    /// opens the "not yet built" Dialog.
    pub fn verdict(&self, effect: &E, binding: Option<&PageBinding>) -> Verdict
    where
        E: PartialEq,
    {
        self.verdict_of(effect, self.availability(effect, binding))
    }

    /// The [`Verdict`] for `effect` given why it can't run and its title (`blocked`, as
    /// [`Self::availability`] answers), `None` while it can.
    fn verdict_of(&self, effect: &E, blocked: Option<(String, Unavailable)>) -> Verdict {
        let Some((title, reason)) = blocked else {
            return Verdict::Run;
        };
        match reason {
            Unavailable::NoOpenLedger => Verdict::Refuse,
            Unavailable::NotYetBuilt => {
                match (self.noun)(effect).filter(|noun| (self.availability.placeholder)(*noun)) {
                    Some(noun) => Verdict::Placeholder(noun),
                    None => Verdict::NotYetBuilt { title },
                }
            }
        }
    }

    /// The input typed so far, `None` while closed.
    pub fn input(&self) -> Option<&str> {
        self.session.as_ref().map(|session| session.input.text())
    }

    /// The input as its text field draws it, `None` while closed. It has no label or placeholder
    /// of its own: the Client draws the palette's `:` beside it.
    pub fn text_field(&self) -> Option<TextFieldView> {
        self.session
            .as_ref()
            .map(|session| session.input.view(String::new(), String::new(), true))
    }

    /// One edit to the input: typing, the clipboard, the caret and word keys, the mouse. Only an
    /// edit that changes the text puts the selection back on the first match and ends a history
    /// walk; a caret move or a selection leaves the selected Command where it is.
    pub fn edit(&mut self, edit: TextEdit) -> PaletteOutcome<E> {
        self.unhover();
        let Some(session) = self.session.as_mut() else {
            return PaletteOutcome::Ignored;
        };
        let before = session.input.text().to_owned();
        session.input.edit(edit);
        if session.input.text() != before {
            session.selected = 0;
            session.history_cursor = None;
            self.rematch();
        }
        self.follow_selection();
        PaletteOutcome::Changed
    }

    /// Resolves `chord` through the palette's keymap, then the Dialog keymap. A key neither binds,
    /// a list step's letter included, is not the palette's: the Client types it into the input
    /// ([`Self::edit`]).
    pub fn key(
        &mut self,
        chord: &str,
        keymap: &Keymap<PaletteCommand>,
        dialog_keymap: &Keymap<DialogCommand>,
    ) -> PaletteOutcome<E> {
        if self.session.is_none() {
            return PaletteOutcome::Ignored;
        }
        let outcome = if keymap.event(chord) == Some(PaletteCommand::HistoryBack) {
            self.history_back()
        } else {
            match dialog_keymap.event(chord) {
                Some(DialogCommand::Back) => {
                    self.close();
                    PaletteOutcome::Closed
                }
                Some(DialogCommand::Select) => self.select(),
                Some(DialogCommand::SelectNext) => {
                    self.move_selection(Step::Next, 1);
                    PaletteOutcome::Changed
                }
                Some(DialogCommand::SelectPrevious) => {
                    self.move_selection(Step::Prev, 1);
                    PaletteOutcome::Changed
                }
                Some(DialogCommand::NextField) => self.complete(),
                _ => PaletteOutcome::Ignored,
            }
        };
        self.took(outcome)
    }

    /// What the palette draws, `None` while closed. `keymap` and `dialog_keymap` word the footer.
    /// Only the rows in view are built, so `rows` is the window and the window all of it.
    pub fn view_model(
        &self,
        keymap: &Keymap<PaletteCommand>,
        dialog_keymap: &Keymap<DialogCommand>,
    ) -> Option<PaletteViewModel> {
        self.model(keymap, dialog_keymap, false)
    }

    /// [`Self::view_model`] with every row the input lists built, in view or not, and `window` the
    /// range of them in view: for a test that reads past the window.
    #[doc(hidden)]
    pub fn view_model_every_row(
        &self,
        keymap: &Keymap<PaletteCommand>,
        dialog_keymap: &Keymap<DialogCommand>,
    ) -> Option<PaletteViewModel> {
        self.model(keymap, dialog_keymap, true)
    }

    /// The view model, with only the rows in view built unless `every_row`. The window, the
    /// selected row and the thumb come first from [`row_layout`], which builds no row.
    fn model(
        &self,
        keymap: &Keymap<PaletteCommand>,
        dialog_keymap: &Keymap<DialogCommand>,
        every_row: bool,
    ) -> Option<PaletteViewModel> {
        let session = self.session.as_ref()?;
        let Layout {
            head,
            selected,
            len,
            window,
            thumb,
            ..
        } = self.layout(session);
        let matches = &session.matches;
        let built = if every_row { 0..len } else { window.clone() };
        let (rows, selected_row, more_below) =
            self.rows(matches, selected, session.hovered, head, built, window.end);
        let window = if every_row { window } else { 0..rows.len() };

        let argument = matches
            .get(selected)
            .and_then(|&index| self.resolved_argument(&self.entries[index], session.input.text()));
        let chord = |command| dialog_keymap.hint_chord(command).to_string();
        Some(PaletteViewModel {
            argument,
            columns: self.columns(matches),
            input: session.input.view(String::new(), String::new(), true),
            match_count: matches.len(),
            total: self.entries.len(),
            rows,
            window,
            more_below,
            thumb,
            selected_row,
            keys: PaletteKeys {
                step_previous: chord(SELECT_PREVIOUS),
                step_next: chord(SELECT_NEXT),
                complete: chord(NEXT_FIELD),
                run: chord(SELECT),
                history: keymap.hint_chord(HISTORY_BACK).to_string(),
                close: chord(BACK),
            },
        })
    }

    /// The widest typed signature and key over every one of `matches`, first on a tie.
    fn columns(&self, matches: &[usize]) -> PaletteColumns {
        let widest = |mut best: String, candidate: String| {
            if candidate.chars().count() > best.chars().count() {
                best = candidate;
            }
            best
        };
        let mut columns = PaletteColumns::default();
        for &index in matches {
            let typed = format!(":{}", self.indexed[index].signature);
            columns.every_typed.push(typed.clone());
            columns.widest_typed = widest(std::mem::take(&mut columns.widest_typed), typed);
            columns.widest_key = widest(
                std::mem::take(&mut columns.widest_key),
                self.entries[index]
                    .key
                    .clone()
                    .unwrap_or_else(|| "\u{2014}".to_string()),
            );
        }
        columns
    }

    /// The rows in `built` of `matches` as listed under the query `head`, each group headed at
    /// rest (an empty `head`, which only an empty input splits into), the `hovered` match's row
    /// flagged; the `selected` match's row, counted from `built`'s start; and how many Commands
    /// are listed from row `below` on.
    fn rows(
        &self,
        matches: &[usize],
        selected: usize,
        hovered: Option<usize>,
        head: &str,
        built: Range<usize>,
        below: usize,
    ) -> (Vec<PaletteRow>, Option<usize>, usize) {
        let query = head.to_lowercase();
        let mut rows = Vec::with_capacity(built.len());
        let mut selected_row = None;
        let mut more_below = 0;
        walk_rows(
            &self.entries,
            matches,
            head.is_empty(),
            |position, headed, row| {
                if headed && built.contains(&(row - 1)) {
                    rows.push(PaletteRow::Header(
                        self.indexed[matches[position]].group_header.clone(),
                    ));
                }
                if row >= below {
                    more_below += 1;
                }
                if built.contains(&row) {
                    let index = matches[position];
                    let (entry, text) = (&self.entries[index], &self.indexed[index]);
                    if position == selected {
                        selected_row = Some(rows.len());
                    }
                    rows.push(PaletteRow::Entry(PaletteEntryRow {
                        name: entry.name,
                        signature: text.signature.clone(),
                        matched: matched(entry.name, &query),
                        key: entry.key.clone().unwrap_or_else(|| "\u{2014}".to_string()),
                        description: text.description.clone(),
                        selected: position == selected,
                        hovered: hovered == Some(position),
                        unavailable: entry.unavailable,
                    }));
                }
            },
        );
        (rows, selected_row, more_below)
    }

    /// The rows in view from `top` of `len`, kept inside the list, and the thumb while they
    /// overflow the capacity.
    fn window(&self, top: usize, len: usize) -> (Range<usize>, Option<Thumb>) {
        let Some(capacity) = self.capacity.filter(|capacity| *capacity < len) else {
            return (0..len, None);
        };
        let top = top.min(len - capacity);
        #[expect(
            clippy::cast_precision_loss,
            reason = "a palette lists a few hundred rows at most, well inside f32's exact integers"
        )]
        let thumb = Thumb {
            offset: top as f32 / len as f32,
            length: capacity as f32 / len as f32,
        };
        (top..top + capacity, Some(thumb))
    }

    /// Scrolls the window just enough to show the selected row, and the header above it when it
    /// is the first of its group.
    fn follow_selection(&mut self) {
        let Some(capacity) = self.capacity else {
            return;
        };
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let Layout {
            len,
            selected_row,
            headed,
            ..
        } = self.layout(session);
        let mut top = session.top;
        if let Some(row) = selected_row {
            let wanted = if headed { row - 1 } else { row };
            if wanted < top {
                top = wanted;
            } else if row >= top + capacity {
                top = row + 1 - capacity;
            }
        }
        let top = top.min(len.saturating_sub(capacity));
        if let Some(session) = self.session.as_mut() {
            session.top = top;
        }
    }

    /// Splits `input` into the query and its argument: when it starts with the full name of a
    /// Command that takes an argument (case-insensitively, then a space or the end), that name is
    /// the query and the rest, trimmed, the argument. The longest such name wins; any other input
    /// is all query.
    fn split<'a>(&self, input: &'a str) -> (&'a str, &'a str) {
        let best = self
            .entries
            .iter()
            .filter(|entry| !entry.arguments.is_empty())
            .flat_map(|entry| std::iter::once(entry.name).chain(entry.aliases.iter().copied()))
            .filter(|name| {
                input
                    .get(..name.len())
                    .is_some_and(|head| head.eq_ignore_ascii_case(name))
                    && input[name.len()..]
                        .chars()
                        .next()
                        .is_none_or(|next| next == ' ')
            })
            .max_by_key(|name| name.len());
        match best {
            Some(name) => (&input[..name.len()], input[name.len()..].trim()),
            None => (input, ""),
        }
    }

    /// Matches the open session's input afresh: the one caller of [`Self::matches`], run as the
    /// input's text or the entries change and on opening.
    fn rematch(&mut self) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let matches = self.matches(session.input.text());
        if let Some(session) = self.session.as_mut() {
            session.matches = matches;
            #[cfg(test)]
            {
                session.rematched += 1;
            }
        }
    }

    /// The index of every entry matching `input`'s query case-insensitively, against its name, an
    /// alias, its description or group, ranked by [`rank`]; ties keep the entries' order.
    fn matches(&self, input: &str) -> Vec<usize> {
        let needle = self.split(input).0.to_lowercase();
        let mut matches: Vec<usize> = self
            .indexed
            .iter()
            .enumerate()
            .filter(|(_, text)| {
                needle.is_empty()
                    || text.name.contains(&needle)
                    || text.aliases.iter().any(|alias| alias.contains(&needle))
                    || text.description_lower.contains(&needle)
                    || text.group_header_lower.contains(&needle)
            })
            .map(|(index, _)| index)
            .collect();
        matches.sort_by_cached_key(|&index| rank(&self.indexed[index], &needle));
        matches
    }

    /// The text after `input`'s Command name, untrimmed: the whole input when it names none, so
    /// nothing follows it. The one place the split's tail is taken off the input.
    fn after_name<'a>(&self, input: &'a str) -> &'a str {
        let (head, _) = self.split(input);
        &input[head.len()..]
    }

    /// The values typed for `entry`'s Arguments in `input`, one per Argument (see
    /// [`argument_values`]), `None` when `input` doesn't name `entry` or it takes no Arguments.
    /// The one reading of the split both the preview and the run resolve through.
    fn typed_values(&self, entry: &PaletteEntry<E>, input: &str) -> Option<Vec<String>> {
        let (head, typed) = self.split(input);
        if entry.arguments.is_empty() || !names(entry, head) {
            return None;
        }
        Some(argument_values(entry.arguments.len(), typed))
    }

    /// `entry`'s Arguments resolved against `input`, when it names `entry` and `entry` takes any:
    /// each typed value against its placeholder, a record's own name for one naming a record or
    /// the refusal for a name matching none, else the placeholder's preview.
    fn resolved_argument(&self, entry: &PaletteEntry<E>, input: &str) -> Option<String> {
        let values = self.typed_values(entry, input)?;
        Some(
            entry
                .arguments
                .iter()
                .enumerate()
                .map(|(index, argument)| {
                    let value = match (
                        values.get(index).filter(|value| !value.is_empty()),
                        argument.record,
                    ) {
                        (None, _) => (argument.preview)(),
                        (Some(value), None) => value.clone(),
                        (Some(value), Some(kind)) => self
                            .record_named(kind, value)
                            .map_or_else(|| no_record_named(kind, value), |(name, _)| name),
                    };
                    format!("{} {value}", placeholder(argument))
                })
                .collect::<Vec<_>>()
                .join(" \u{b7} "),
        )
    }

    /// `kind`'s records in name order, ignoring case: the order Tab completes in.
    fn records_in_name_order(&self, kind: RecordKind) -> Vec<(String, RowID)> {
        let mut records = self
            .records
            .as_ref()
            .map(|records| records.palette_records(kind))
            .unwrap_or_default();
        records.sort_by(|(a, _), (b, _)| lowercased(a).cmp(lowercased(b)));
        records
    }

    /// The first of `kind`'s records, in name order, named `name` exactly, ignoring case. Every
    /// record it could be shares one lowercased name, so name order among them is the port's
    /// order and no sort is needed.
    fn record_named(&self, kind: RecordKind, name: &str) -> Option<(String, RowID)> {
        self.records
            .as_ref()?
            .palette_records(kind)
            .into_iter()
            .find(|(record, _)| lowercased(record).eq(lowercased(name)))
    }

    /// The input with the Argument being typed, the last, completed to the first of its `values`,
    /// or of its kind's record names in name order, that it begins, ignoring case, and quoted when
    /// it has spaces and another Argument follows it; `None` when the input names no Command
    /// taking Arguments, the last is empty or nothing fits.
    fn completed_argument(&self, input: &str) -> Option<String> {
        let (head, _) = self.split(input);
        let entry = self
            .entries
            .iter()
            .find(|entry| !entry.arguments.is_empty() && names(entry, head))?;
        let typed = self.after_name(input).trim_start();
        let values = argument_values(entry.arguments.len(), typed);
        let (last, before) = values.split_last()?;
        if last.is_empty() {
            return None;
        }
        let argument = entry.arguments.get(before.len())?;
        let value = match argument.record {
            Some(kind) => self
                .records_in_name_order(kind)
                .into_iter()
                .map(|(name, _)| name)
                .find(|name| begins_ignoring_case(name, last))?,
            None => argument
                .values
                .iter()
                .find(|value| begins_ignoring_case(value, last))?
                .to_string(),
        };
        let followed = entry.arguments.len() - 1;
        let mut completed = head.to_string();
        for (index, typed) in before.iter().chain(std::iter::once(&value)).enumerate() {
            completed.push(' ');
            completed.push_str(&quoted(typed, index < followed));
        }
        Some(completed)
    }

    /// The argument typed after the input's Command, trimmed; empty while closed or for none.
    fn argument(&self) -> String {
        self.input()
            .map(|input| self.after_name(input).trim().to_string())
            .unwrap_or_default()
    }

    /// The values typed for `entry`'s Arguments, each record named resolved to its id; `None` when
    /// a name matches no record of its kind, so the Command can't run.
    fn argument_values(&self, entry: &PaletteEntry<E>) -> Option<Vec<ArgumentValue>> {
        let input = self.input().unwrap_or_default();
        let Some(values) = self.typed_values(entry, input) else {
            return Some(Vec::new());
        };
        values
            .into_iter()
            .zip(entry.arguments)
            .filter(|(value, _)| !value.is_empty())
            .map(|(value, argument)| match argument.record {
                Some(kind) => self
                    .record_named(kind, &value)
                    .map(|(_, id)| ArgumentValue::Record(id)),
                None => Some(ArgumentValue::Text(value)),
            })
            .collect()
    }

    fn selected(&self) -> Option<&PaletteEntry<E>> {
        let session = self.session.as_ref()?;
        let index = *session.matches.get(session.selected)?;
        self.entries.get(index)
    }

    /// Replaces the input, the caret at its end and nothing selected, putting the selection back
    /// on the first match and ending a history walk.
    fn replace_input(&mut self, text: String) -> PaletteOutcome<E> {
        let Some(session) = self.session.as_mut() else {
            return PaletteOutcome::Ignored;
        };
        session.input.set_text(text);
        session.selected = 0;
        session.history_cursor = None;
        self.rematch();
        self.follow_selection();
        PaletteOutcome::Changed
    }

    /// Selects the Command on visible row `row` (group headers counted), as stepping onto it
    /// would: the status line, the resolved Argument and an Unavailable row's reason follow. A
    /// group header, or a row out of view, is ignored. The input keeps its text and caret.
    pub(crate) fn select_row(&mut self, row: usize) -> PaletteOutcome<E> {
        let Some(position) = self.position_in_view(row) else {
            return PaletteOutcome::Ignored;
        };
        if let Some(session) = self.session.as_mut() {
            session.selected = position;
        }
        self.follow_selection();
        PaletteOutcome::Changed
    }

    /// Rests the hover on visible row `row`, or on none. A group header, or a row out of view,
    /// rests on none. Whether the hover changed.
    pub(crate) fn hover(&mut self, row: Option<usize>) -> bool {
        let hovered = row.and_then(|row| self.position_in_view(row));
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        let changed = session.hovered != hovered;
        session.hovered = hovered;
        changed
    }

    /// The wheel moving `rows` rows, positive towards the end of the list: added to the part of a
    /// row carried from the last turn the same way, it steps the selection once per whole row and
    /// carries the rest, so a notch (one row) steps one and a trackpad's small deltas add up. A
    /// turn the other way drops what was carried. Clears the hover once it steps.
    pub(crate) fn scroll(&mut self, rows: f32) -> PaletteOutcome<E> {
        let Some(session) = self.session.as_mut() else {
            return PaletteOutcome::Ignored;
        };
        let carried = if (session.wheel > 0.0) == (rows > 0.0) {
            session.wheel
        } else {
            0.0
        };
        let total = carried + rows;
        let whole = total.trunc();
        session.wheel = total - whole;
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "abs makes the whole rows positive, and step_by clamps the count at the list's end, so any wheel delta stays in range"
        )]
        let steps = whole.abs() as usize;
        if steps == 0 {
            return PaletteOutcome::Ignored;
        }
        let step = if whole > 0.0 {
            Step::HalfPageDown
        } else {
            Step::HalfPageUp
        };
        if self.move_selection(step, steps) {
            self.took(PaletteOutcome::Changed)
        } else {
            PaletteOutcome::Ignored
        }
    }

    /// `outcome`, clearing the hover first unless the palette ignored the input: any key, step or
    /// run it takes moves the pointer's row out from under it.
    fn took(&mut self, outcome: PaletteOutcome<E>) -> PaletteOutcome<E> {
        if !matches!(outcome, PaletteOutcome::Ignored) {
            self.unhover();
        }
        outcome
    }

    /// Clears the hover.
    fn unhover(&mut self) {
        if let Some(session) = self.session.as_mut() {
            session.hovered = None;
        }
    }

    /// Where both drawing and the pointer start from: the query, the selection clamped to the
    /// matches, the row count and the window, so a click lands on the row drawn.
    fn layout<'a>(&self, session: &'a Session) -> Layout<'a> {
        let (head, _) = self.split(session.input.text());
        let selected = session
            .selected
            .min(session.matches.len().saturating_sub(1));
        let (len, selected_row, headed) =
            row_layout(&self.entries, &session.matches, selected, head.is_empty());
        let (window, thumb) = self.window(session.top, len);
        Layout {
            head,
            selected,
            len,
            selected_row,
            headed,
            window,
            thumb,
        }
    }

    /// The match position of the Command on visible row `visible`, `None` for a group header, a
    /// row out of view or a closed palette.
    fn position_in_view(&self, visible: usize) -> Option<usize> {
        let session = self.session.as_ref()?;
        let Layout { head, window, .. } = self.layout(session);
        let row = window.start + visible;
        if !window.contains(&row) {
            return None;
        }
        let mut found = None;
        walk_rows(
            &self.entries,
            &session.matches,
            head.is_empty(),
            |position, _, at| {
                if at == row {
                    found = Some(position);
                }
            },
        );
        found
    }

    /// Moves the selection by `step` through `lib_list_cursor::step_by`, a half-page step being
    /// `half_page` rows (the wheel's whole rows), clamped to the matches, and follows it. Answers
    /// whether it moved.
    fn move_selection(&mut self, step: Step, half_page: usize) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        let before = session.selected;
        session.selected = lib_list_cursor::step_by(before, session.matches.len(), step, half_page);
        let moved = session.selected != before;
        self.follow_selection();
        moved
    }

    /// Completes the Argument being typed to the first of its values it begins; else fills the
    /// input with the selected Command's name, with a trailing space and any argument already
    /// typed for one taking Arguments. Nothing with nothing selected.
    fn complete(&mut self) -> PaletteOutcome<E> {
        if let Some(completed) = self
            .input()
            .and_then(|input| self.completed_argument(input))
        {
            return self.replace_input(completed);
        }
        let Some((name, takes_argument)) = self
            .selected()
            .map(|entry| (entry.name, !entry.arguments.is_empty()))
        else {
            return PaletteOutcome::Ignored;
        };
        // As typed after the name, so a space typed after a value stays for the next one.
        let argument = self
            .input()
            .map(|input| self.after_name(input).trim_start().to_string())
            .unwrap_or_default();
        let mut input = name.to_string();
        if takes_argument {
            input.push(' ');
            input.push_str(&argument);
        }
        self.replace_input(input)
    }

    /// Recalls the next older Command run into the input: the newest first, clamped at the oldest.
    fn history_back(&mut self) -> PaletteOutcome<E> {
        let Some(session) = self.session.as_mut() else {
            return PaletteOutcome::Ignored;
        };
        if self.history.is_empty() {
            return PaletteOutcome::Ignored;
        }
        let next = session
            .history_cursor
            .map_or(0, |index| (index + 1).min(self.history.len() - 1));
        session.history_cursor = Some(next);
        session.input.set_text(self.history[next].clone());
        session.selected = 0;
        self.rematch();
        self.follow_selection();
        PaletteOutcome::Changed
    }

    /// The submit key's answer without its chord, for a double-click on a row: what enter does
    /// through [`Self::key`], so a Select left unbound still runs it. Clears the hover as `key`
    /// does on a key it takes.
    pub(crate) fn submit(&mut self) -> PaletteOutcome<E> {
        if self.session.is_none() {
            return PaletteOutcome::Ignored;
        }
        let outcome = self.select();
        self.took(outcome)
    }

    /// Closes the palette, returning the selected Command to run and recording it in the history
    /// as typed, argument and all. With nothing matching it just closes. On a Command needing a
    /// Ledger with none open it does nothing, the palette left open; one not yet built is returned
    /// like any other, for the Shell to show where it will be (ADR-0065's 2026-12-02 amendment).
    fn select(&mut self) -> PaletteOutcome<E> {
        let selected = self.selected();
        if selected.is_some_and(|entry| entry.unavailable == Some(Unavailable::NoOpenLedger)) {
            return PaletteOutcome::Ignored;
        }
        let chosen = match selected {
            Some(entry) => {
                // A name matching no record is refused where the status line already says so.
                let Some(arguments) = self.argument_values(entry) else {
                    return PaletteOutcome::Ignored;
                };
                let verdict = self.verdict_of(
                    &entry.effect,
                    entry
                        .unavailable
                        .map(|reason| (entry.name.to_string(), reason)),
                );
                Some((entry.name, entry.effect.clone(), arguments, verdict))
            }
            None => None,
        };
        let argument = self.argument();
        self.close();
        let Some((name, effect, arguments, verdict)) = chosen else {
            return PaletteOutcome::Closed;
        };
        let typed = if argument.is_empty() {
            name.to_string()
        } else {
            format!("{name} {argument}")
        };
        self.history.retain(|entry| *entry != typed);
        self.history.insert(0, typed);
        PaletteOutcome::Run(PaletteRun {
            name,
            effect,
            arguments,
            verdict,
            arrived: false,
        })
    }
}

impl<P: Copy + PartialEq> PalettePresenter<PaletteEffect<P, ClientCommand<P>>> {
    /// [`Self::verdict`] for a module key on `page` bound by `binding`, running its Command
    /// there. On [`Verdict::Run`] the Client hands the key to its View.
    pub fn module_key_verdict(&self, page: ActiveView<P>, binding: &PageBinding) -> Verdict {
        let effect = ClientCommand::Module {
            page,
            command: binding.command,
        }
        .palette_effect();
        self.verdict(&effect, Some(binding))
    }
}

/// Whether `head` is `entry`'s name or one of its aliases, ignoring case.
fn names<E>(entry: &PaletteEntry<E>, head: &str) -> bool {
    head.eq_ignore_ascii_case(entry.name)
        || entry
            .aliases
            .iter()
            .any(|alias| head.eq_ignore_ascii_case(alias))
}

/// Walks `matches`, indices into `entries`, as the list draws them, calling `row` with each
/// match's position in `matches`, whether a group header sits right above it (at rest, the first
/// of its group) and the match's own row, headers counted. Returns the row count. Where a header
/// sits and which row each takes are decided here alone, so [`PalettePresenter::rows`],
/// [`row_layout`] and the pointer can't disagree.
fn walk_rows<E>(
    entries: &[PaletteEntry<E>],
    matches: &[usize],
    at_rest: bool,
    mut row: impl FnMut(usize, bool, usize),
) -> usize {
    let mut last_group: Option<CommandGroup> = None;
    let mut at = 0;
    for (position, &index) in matches.iter().enumerate() {
        let group = entries[index].group;
        let headed = at_rest && last_group != Some(group);
        if headed {
            last_group = Some(group);
            at += 1;
        }
        row(position, headed, at);
        at += 1;
    }
    at
}

/// The row count every one of `matches` takes as listed, the `selected` match's row and whether a
/// group header sits right above it, without building the rows' text.
fn row_layout<E>(
    entries: &[PaletteEntry<E>],
    matches: &[usize],
    selected: usize,
    at_rest: bool,
) -> (usize, Option<usize>, bool) {
    let mut selected_row = None;
    let mut headed_selected = false;
    let len = walk_rows(entries, matches, at_rest, |index, headed, row| {
        if index == selected {
            selected_row = Some(row);
            headed_selected = headed;
        }
    });
    (len, selected_row, headed_selected)
}

/// Ranks an entry's `text` against a lowercased, possibly empty `needle`: `0` for the needle being
/// the whole name, so a Command's own name outranks another's alias that starts with it
/// (`accounts` over `settings accounts`, which `accounts settings` aliases), `1` for a name or alias
/// starting with it (every entry at rest, so the entries' order wins), `2` for the needle anywhere
/// in the name, an alias or the group, `3` for a match in the description alone.
fn rank(text: &Indexed, needle: &str) -> u8 {
    if !needle.is_empty() && text.name == needle {
        0
    } else if needle.is_empty()
        || text.name.starts_with(needle)
        || text.aliases.iter().any(|alias| alias.starts_with(needle))
    {
        1
    } else if text.name.contains(needle)
        || text.aliases.iter().any(|alias| alias.contains(needle))
        || text.group_header_lower.contains(needle)
    {
        2
    } else {
        3
    }
}

/// An Argument's placeholder as drawn: `<account>`, or `[path]` when optional.
fn placeholder(argument: &Argument) -> String {
    if argument.optional {
        format!("[{}]", argument.placeholder)
    } else {
        format!("<{}>", argument.placeholder)
    }
}

/// `name` then each of `arguments`' placeholders, space-separated: `accounts delete [account]`.
pub fn signature(name: &str, arguments: &[Argument]) -> String {
    std::iter::once(name.to_string())
        .chain(arguments.iter().map(placeholder))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `typed` split into a value per Argument, of `count`: a word or a double-quoted run each, its
/// quotes dropped (a quote still open runs to the end), the last taking the rest, so a final
/// Account name keeps its spaces (`Home Loan`). A space after a value with nothing yet typed after
/// it is an empty next value, so Tab has nothing to complete there.
fn argument_values(count: usize, typed: &str) -> Vec<String> {
    let mut values = Vec::new();
    if typed.is_empty() || count == 0 {
        return values;
    }
    let mut rest = typed;
    while values.len() + 1 < count {
        let (value, after) = match rest.strip_prefix('"') {
            Some(open) => match open.find('"') {
                Some(end) => (&open[..end], &open[end + 1..]),
                None => (open, ""),
            },
            None => match rest.find(' ') {
                Some(end) => (&rest[..end], &rest[end..]),
                None => (rest, ""),
            },
        };
        values.push(value.to_string());
        let next = after.trim_start();
        if next.is_empty() {
            if after.is_empty() {
                return values;
            }
            values.push(String::new());
            return values;
        }
        rest = next;
    }
    let last = rest.trim_end();
    let last = last
        .strip_prefix('"')
        .map_or(last, |open| open.strip_suffix('"').unwrap_or(open));
    values.push(last.to_string());
    values
}

/// `value` as typed back into the input: in double quotes when it has a space and another
/// Argument follows it, so the split reads it whole.
fn quoted(value: &str, followed: bool) -> String {
    if followed && value.contains(' ') {
        format!("\"{value}\"")
    } else {
        value.to_string()
    }
}

/// The status line's refusal of `name`, which names no record of `kind`.
fn no_record_named(kind: RecordKind, name: &str) -> String {
    match kind {
        RecordKind::Account => msg::palette_no_account_named(name),
        RecordKind::Category => msg::palette_no_category_named(name),
        RecordKind::Unit => msg::palette_no_unit_named(name),
        RecordKind::Tag => msg::palette_no_tag_named(name),
        RecordKind::Payee => msg::palette_no_payee_named(name),
        RecordKind::Location => msg::palette_no_location_named(name),
        RecordKind::Institution => msg::palette_no_institution_named(name),
        RecordKind::Budget => msg::palette_no_budget_named(name),
        RecordKind::BillPlan => msg::palette_no_bill_plan_named(name),
        RecordKind::DocumentType => msg::palette_no_document_type_named(name),
    }
}

/// `text` lowercased a char at a time, so two names compare ignoring case without a lowercased
/// copy of either.
fn lowercased(text: &str) -> impl Iterator<Item = char> + '_ {
    text.chars().flat_map(char::to_lowercase)
}

/// Whether `text` begins with `prefix`, ignoring case.
fn begins_ignoring_case(text: &str, prefix: &str) -> bool {
    let mut text = lowercased(text);
    lowercased(prefix).all(|char| text.next() == Some(char))
}

/// The first case-insensitive occurrence of `needle` in `name`; `None` for an empty needle.
fn matched(name: &str, needle: &str) -> Option<Range<usize>> {
    if needle.is_empty() {
        return None;
    }
    let start = name.to_lowercase().find(needle)?;
    Some(start..start + needle.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A palette whose every Command's effect is its name.
    type TestPalette = PalettePresenter<&'static str>;

    /// A palette built with `availability`, whose `cash` shows Cash and `reports` Reports.
    fn test_palette(availability: Availability<&'static str>) -> TestPalette {
        TestPalette::with_nouns(availability, |effect| match *effect {
            "cash" => Some(Noun::Cash),
            "reports" => Some(Noun::Reports),
            _ => None,
        })
    }

    /// The listing of a Command `name` under `group`, unbound, running `name`.
    fn listing(
        name: &'static str,
        group: CommandGroup,
        description: fn() -> String,
        arguments: &'static [Argument],
    ) -> Listing<&'static str> {
        Listing {
            group,
            binding: PageBinding {
                command: name,
                chord: String::new(),
                palette: Palette::Listed {
                    name,
                    description,
                    arguments,
                    aliases: &[],
                },
                not_yet_built: false,
            },
            effect: name,
        }
    }

    /// `listing` with its Command aliases.
    fn aliasing(
        mut listing: Listing<&'static str>,
        aliases: &'static [&'static str],
    ) -> Listing<&'static str> {
        if let Palette::Listed {
            aliases: ref mut held,
            ..
        } = listing.binding.palette
        {
            *held = aliases;
        }
        listing
    }

    /// `listing` marked not yet built.
    fn not_yet_built(mut listing: Listing<&'static str>) -> Listing<&'static str> {
        listing.binding.not_yet_built = true;
        listing
    }

    fn plain() -> String {
        "goes somewhere".to_string()
    }

    fn account_preview() -> String {
        "Home Loan".to_string()
    }

    fn category_preview() -> String {
        "dining".to_string()
    }

    fn amount_preview() -> String {
        "300.00".to_string()
    }

    fn theme_preview() -> String {
        "nord".to_string()
    }

    const ACCOUNT: &[Argument] = &[Argument {
        placeholder: "account",
        optional: true,
        preview: account_preview,
        values: &[],
        record: None,
    }];

    const CATEGORY_AMOUNT: &[Argument] = &[
        Argument {
            placeholder: "category",
            optional: false,
            preview: category_preview,
            values: &[],
            record: None,
        },
        Argument {
            placeholder: "amount",
            optional: true,
            preview: amount_preview,
            values: &[],
            record: None,
        },
    ];

    const THEME: &[Argument] = &[Argument {
        placeholder: "theme",
        optional: false,
        preview: theme_preview,
        values: &["catppuccin", "Gruvbox", "gruvbox-light", "nord"],
        record: None,
    }];

    fn preferences() -> String {
        "the ledger preferences".to_string()
    }

    /// A registry in the Client's shape: grouped under headers in group order, a noun before its
    /// verbs.
    fn listings() -> Vec<Listing<&'static str>> {
        let mut dashboard = listing("dashboard", CommandGroup::Screens, plain, &[]);
        dashboard.binding.chord = "g d".to_string();
        vec![
            listing("open", CommandGroup::Ledger, plain, &[]),
            listing("close", CommandGroup::Ledger, plain, &[]),
            dashboard,
            listing("settings", CommandGroup::Settings, preferences, &[]),
            listing("accounts", CommandGroup::Accounts, plain, &[]),
            listing("accounts new", CommandGroup::Accounts, plain, ACCOUNT),
            listing("accounts edit", CommandGroup::Accounts, plain, ACCOUNT),
            listing("accounts delete", CommandGroup::Accounts, plain, ACCOUNT),
            listing(
                "transactions reports",
                CommandGroup::Transactions,
                plain,
                &[],
            ),
            listing("budgets", CommandGroup::Budgets, plain, &[]),
            listing("budgets new", CommandGroup::Budgets, plain, &[]),
            listing("reports", CommandGroup::Reports, plain, &[]),
        ]
    }

    /// A palette listing `listings` under the test rule, with a Ledger open or not.
    fn listing_under(listings: &[Listing<&'static str>], ledger_open: bool) -> TestPalette {
        let mut palette = test_palette(test_rule());
        palette.set_listings(listings, ledger_open);
        palette
    }

    fn palette() -> TestPalette {
        listing_under(&listings(), true)
    }

    /// Presses each space-separated chord as a Client routes it, under the keymaps `config` binds:
    /// a caret key is the input's edit, any other is offered to the palette, and one it doesn't
    /// take that types a character types it. Returns what the last did to the palette.
    fn press_under(
        palette: &mut TestPalette,
        config: &KeyBindingConfig,
        chords: &str,
    ) -> PaletteOutcome<&'static str> {
        let keymap = palette_keymap(config);
        let dialog = crate::dialog::dialog_keymap(config);
        let mut outcome = PaletteOutcome::Ignored;
        for chord in chords.split(' ') {
            let typed = match chord {
                "space" => Some(' '),
                _ if chord.chars().count() == 1 => chord.chars().next(),
                _ => None,
            };
            let caret = match chord {
                "backspace" => Some(TextEdit::Backspace),
                "left" => Some(TextEdit::Left { extend: false }),
                "right" => Some(TextEdit::Right { extend: false }),
                _ => None,
            };
            outcome = match caret {
                Some(edit) => palette.edit(edit),
                None => match palette.key(chord, &keymap, &dialog) {
                    PaletteOutcome::Ignored => typed.map_or(PaletteOutcome::Ignored, |ch| {
                        palette.edit(TextEdit::Insert(ch))
                    }),
                    taken => taken,
                },
            };
        }
        outcome
    }

    /// [`press_under`] the default keymaps.
    fn press(palette: &mut TestPalette, chords: &str) -> PaletteOutcome<&'static str> {
        press_under(palette, &KeyBindingConfig::default(), chords)
    }

    /// Types `text` a character at a time.
    fn type_text(palette: &mut TestPalette, text: &str) {
        for edit in lib_viper::typed(text) {
            palette.edit(edit);
        }
    }

    fn opened() -> TestPalette {
        let mut palette = palette();
        palette.open();
        palette
    }

    fn typed(text: &str) -> TestPalette {
        let mut palette = opened();
        type_text(&mut palette, text);
        palette
    }

    /// What the palette draws under `config`'s keymaps, `None` while closed.
    fn view_under(palette: &TestPalette, config: &KeyBindingConfig) -> Option<PaletteViewModel> {
        palette.view_model(
            &palette_keymap(config),
            &crate::dialog::dialog_keymap(config),
        )
    }

    fn view(palette: &TestPalette) -> Option<PaletteViewModel> {
        view_under(palette, &KeyBindingConfig::default())
    }

    fn model(palette: &TestPalette) -> PaletteViewModel {
        view(palette).expect("the palette is open")
    }

    fn input(palette: &TestPalette) -> String {
        model(palette).input.text
    }

    fn names(palette: &TestPalette) -> Vec<&'static str> {
        model(palette)
            .rows
            .into_iter()
            .filter_map(|row| match row {
                PaletteRow::Entry(entry) => Some(entry.name),
                PaletteRow::Header(_) => None,
            })
            .collect()
    }

    fn selected(palette: &TestPalette) -> Option<&'static str> {
        model(palette).rows.into_iter().find_map(|row| match row {
            PaletteRow::Entry(entry) if entry.selected => Some(entry.name),
            _ => None,
        })
    }

    fn headers(palette: &TestPalette) -> Vec<String> {
        model(palette)
            .rows
            .into_iter()
            .filter_map(|row| match row {
                PaletteRow::Header(group) => Some(group),
                PaletteRow::Entry(_) => None,
            })
            .collect()
    }

    /// The listed row called `name`.
    fn row_named(palette: &TestPalette, name: &str) -> PaletteEntryRow {
        model(palette)
            .rows
            .into_iter()
            .find_map(|row| match row {
                PaletteRow::Entry(entry) if entry.name == name => Some(entry),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name} is listed"))
    }

    /// Runs `text` from a freshly opened palette.
    fn run(palette: &mut TestPalette, text: &str) -> PaletteOutcome<&'static str> {
        palette.open();
        type_text(palette, text);
        press(palette, "enter")
    }

    #[test]
    fn opening_lists_every_command_on_an_empty_input_the_first_selected() {
        let palette = opened();

        assert_eq!(input(&palette), "");
        assert_eq!(names(&palette).len(), listings().len());
        assert_eq!(model(&palette).match_count, listings().len());
        assert_eq!(model(&palette).total, listings().len());
        assert_eq!(selected(&palette), Some("open"));
    }

    #[test]
    fn a_closed_palette_draws_nothing_and_takes_no_key() {
        let mut palette = palette();

        assert_eq!(view(&palette), None);
        assert_eq!(press(&mut palette, "a"), PaletteOutcome::Ignored);
    }

    #[test]
    fn typing_appends_to_the_input_and_backspace_deletes() {
        let mut palette = typed("bud");
        assert_eq!(input(&palette), "bud");

        assert_eq!(press(&mut palette, "backspace"), PaletteOutcome::Changed);
        assert_eq!(input(&palette), "bu");

        press(&mut palette, "backspace backspace backspace");
        assert_eq!(input(&palette), "", "backspace on nothing does nothing");
    }

    #[test]
    fn a_list_step_letter_is_typed() {
        let palette = typed("jk");

        assert_eq!(input(&palette), "jk");
    }

    #[test]
    fn a_key_typing_nothing_and_a_dialog_command_the_palette_has_no_use_for_do_nothing() {
        let mut palette = typed("a");

        for chord in ["ctrl+x", "ctrl+enter", "shift+tab"] {
            assert_eq!(
                press(&mut palette, chord),
                PaletteOutcome::Ignored,
                "{chord}"
            );
        }
        assert_eq!(input(&palette), "a");
        assert!(palette.is_open());
    }

    #[test]
    fn the_resting_list_heads_each_group_once_and_a_filtered_list_has_no_headers() {
        let palette = opened();
        assert_eq!(
            headers(&palette),
            [
                CommandGroup::Ledger,
                CommandGroup::Screens,
                CommandGroup::Settings,
                CommandGroup::Accounts,
                CommandGroup::Transactions,
                CommandGroup::Budgets,
                CommandGroup::Reports,
            ]
            .map(CommandGroup::header)
        );

        assert!(headers(&typed("acc")).is_empty());
    }

    #[test]
    fn typing_filters_to_the_commands_matching_by_name_description_or_group() {
        let palette = typed("budg");
        assert_eq!(names(&palette), ["budgets", "budgets new"]);
        assert_eq!(model(&palette).match_count, 2);

        let by_group = typed("ledger");
        assert!(names(&by_group).contains(&"open"), "the Ledger group");
        assert!(
            names(&by_group).contains(&"settings"),
            "its description says ledger"
        );

        assert!(names(&typed("zzzq")).is_empty());
        assert_eq!(selected(&typed("zzzq")), None);
    }

    #[test]
    fn a_name_prefix_outranks_a_name_or_group_match_which_outranks_a_description_match() {
        assert_eq!(
            names(&typed("reports")),
            ["reports", "transactions reports"]
        );

        let ledger = names(&typed("ledger"));
        let open = ledger.iter().position(|name| *name == "open");
        let settings = ledger.iter().position(|name| *name == "settings");
        assert!(open < settings, "{ledger:?}");
    }

    #[test]
    fn the_matched_part_of_each_name_is_picked_out() {
        let palette = typed("ports");

        assert_eq!(row_named(&palette, "reports").matched, Some(2..7));
        assert_eq!(
            row_named(&palette, "transactions reports").matched,
            Some(15..20)
        );
    }

    #[test]
    fn each_row_shows_its_key_or_a_dash_while_unbound() {
        let palette = opened();

        assert_eq!(row_named(&palette, "dashboard").key, "g d");
        assert_eq!(row_named(&palette, "open").key, "\u{2014}");
    }

    #[test]
    fn select_next_and_previous_move_the_selection_clamped_at_the_ends() {
        let mut palette = typed("acc");
        assert_eq!(selected(&palette), Some("accounts"));

        press(&mut palette, "down");
        assert_eq!(selected(&palette), Some("accounts new"));
        press(&mut palette, "up up");
        assert_eq!(selected(&palette), Some("accounts"), "clamps at the first");

        press(&mut palette, "down down down down down");
        assert_eq!(
            selected(&palette),
            Some("accounts delete"),
            "clamps at the last"
        );
        press(&mut palette, "ctrl+p");
        assert_eq!(
            selected(&palette),
            Some("accounts edit"),
            "ctrl+p steps too"
        );
    }

    #[test]
    fn the_selected_row_counts_the_headers_above_it() {
        let mut palette = opened();
        assert_eq!(
            model(&palette).selected_row,
            Some(1),
            "below the Ledger header"
        );

        press(&mut palette, "down down");
        assert_eq!(selected(&palette), Some("dashboard"));
        assert_eq!(
            model(&palette).selected_row,
            Some(4),
            "below the Screens header"
        );
    }

    #[test]
    fn typing_puts_the_selection_back_on_the_first_match() {
        let mut palette = typed("acc");
        press(&mut palette, "down down");

        type_text(&mut palette, "o");

        assert_eq!(selected(&palette), Some("accounts"));
    }

    fn edit(palette: &mut TestPalette, edit: TextEdit) {
        palette.edit(edit);
    }

    #[test]
    fn a_pasted_command_runs_on_enter_as_a_typed_one_does() {
        let mut palette = opened();

        edit(&mut palette, TextEdit::Paste("  budgets\n".to_string()));
        assert_eq!(
            input(&palette),
            "budgets",
            "cleaned as any single-line paste"
        );
        assert_eq!(selected(&palette), Some("budgets"));

        assert_eq!(
            press(&mut palette, "enter"),
            PaletteOutcome::Run(PaletteRun {
                name: "budgets",
                effect: "budgets",
                arguments: Vec::new(),
                verdict: Verdict::Run,
                arrived: false,
            })
        );
    }

    #[test]
    fn a_paste_puts_the_selection_on_the_first_match_and_ends_a_history_walk() {
        let mut palette = palette();
        run(&mut palette, "reports");
        run(&mut palette, "budgets");
        palette.open();
        press(&mut palette, "ctrl+r ctrl+r");
        assert_eq!(input(&palette), "reports");

        edit(&mut palette, TextEdit::SelectAll);
        edit(&mut palette, TextEdit::Paste("acc".to_string()));
        press(&mut palette, "down down");
        edit(&mut palette, TextEdit::Paste("o".to_string()));
        assert_eq!(input(&palette), "acco");
        assert_eq!(selected(&palette), Some("accounts"));

        edit(&mut palette, TextEdit::SelectAll);
        edit(&mut palette, TextEdit::Paste("x".to_string()));
        press(&mut palette, "ctrl+r");
        assert_eq!(input(&palette), "budgets", "the walk starts again");
    }

    #[test]
    fn a_paste_replaces_the_selected_text() {
        let mut palette = typed("budgets");
        edit(&mut palette, TextEdit::WordLeft { extend: true });

        edit(&mut palette, TextEdit::Paste("reports".to_string()));

        assert_eq!(input(&palette), "reports");
        let field = model(&palette).input;
        assert_eq!(field.caret, "reports".len());
        assert_eq!(field.selection(), None);
    }

    #[test]
    fn left_and_right_move_the_caret_without_moving_the_selected_command() {
        let mut palette = typed("acc");
        press(&mut palette, "down");
        assert_eq!(selected(&palette), Some("accounts new"));

        press(&mut palette, "left left");
        assert_eq!(model(&palette).input.caret, 1);
        assert_eq!(selected(&palette), Some("accounts new"));
        edit(&mut palette, TextEdit::SelectAll);
        assert_eq!(selected(&palette), Some("accounts new"), "a selection too");
        press(&mut palette, "right");
        assert_eq!(selected(&palette), Some("accounts new"));

        press(&mut palette, "left z");
        assert_eq!(input(&palette), "aczc", "typing goes in at the caret");
        assert_eq!(selected(&palette), None, "and refilters");
    }

    #[test]
    fn tab_and_history_back_leave_the_caret_at_the_end_with_nothing_selected() {
        let mut palette = typed("bud");
        press(&mut palette, "left left");

        press(&mut palette, "tab");
        let field = model(&palette).input;
        assert_eq!(field.text, "budgets");
        assert_eq!(field.caret, "budgets".len());
        assert_eq!(field.selection(), None);

        run(&mut palette, "reports");
        palette.open();
        type_text(&mut palette, "xy");
        edit(&mut palette, TextEdit::SelectAll);
        press(&mut palette, "ctrl+r");
        let field = model(&palette).input;
        assert_eq!(field.text, "reports");
        assert_eq!(field.caret, "reports".len());
        assert_eq!(field.selection(), None);
    }

    #[test]
    fn next_field_completes_the_selected_name() {
        let mut palette = typed("bud");
        press(&mut palette, "down");

        assert_eq!(press(&mut palette, "tab"), PaletteOutcome::Changed);

        assert_eq!(input(&palette), "budgets new");
    }

    #[test]
    fn completing_a_command_taking_an_argument_leaves_room_for_it_and_keeps_one_typed() {
        let mut palette = typed("accounts del");
        press(&mut palette, "tab");
        assert_eq!(input(&palette), "accounts delete ");

        let mut palette = typed("accounts delete Home");
        press(&mut palette, "tab");
        assert_eq!(input(&palette), "accounts delete Home");
    }

    #[test]
    fn completing_with_nothing_matching_does_nothing() {
        let mut palette = typed("zzzq");

        assert_eq!(press(&mut palette, "tab"), PaletteOutcome::Ignored);
        assert_eq!(input(&palette), "zzzq");
    }

    #[test]
    fn the_description_bar_gives_the_selected_rows_description_in_full() {
        let palette = typed("settings");
        assert_eq!(model(&palette).description(), Some(preferences().as_str()));
    }

    #[test]
    fn the_description_bar_gives_a_recalled_commands_description() {
        let mut palette = palette();
        run(&mut palette, "settings");
        palette.open();
        press(&mut palette, "ctrl+r");

        assert_eq!(input(&palette), "settings");
        assert_eq!(model(&palette).description(), Some(preferences().as_str()));
    }

    #[test]
    fn an_unavailable_row_gives_its_own_description_on_the_bar() {
        let palette = with_close_unavailable("cl");
        let model = model(&palette);

        assert_eq!(model.description(), Some(plain().as_str()));
        assert!(
            model
                .status(false)
                .is_some_and(|status| status.contains(&Unavailable::NoOpenLedger.reason())),
            "the reason stays on the status line"
        );
    }

    #[test]
    fn the_description_bar_keeps_the_description_while_an_argument_is_typed() {
        let palette = with_arguments("budgets budget-category dining");
        let model = model(&palette);

        assert_eq!(model.description(), Some(plain().as_str()));
        assert_eq!(
            model.status(false),
            Some("<category> dining \u{b7} [amount] 300.00".to_string()),
            "the resolved Argument stays on the status line"
        );
    }

    #[test]
    fn the_description_bar_is_empty_with_no_match() {
        let palette = typed("zzz");
        assert_eq!(model(&palette).description(), None);
    }

    #[test]
    fn a_typed_argument_keeps_its_command_selected_and_runs_with_it_trimmed() {
        let mut palette = typed("Accounts Delete  Home Loan ");
        assert_eq!(names(&palette), ["accounts delete"]);

        assert_eq!(
            press(&mut palette, "enter"),
            PaletteOutcome::Run(PaletteRun {
                name: "accounts delete",
                effect: "accounts delete",
                arguments: vec![ArgumentValue::Text("Home Loan".to_string())],
                verdict: Verdict::Run,
                arrived: false,
            })
        );
    }

    #[test]
    fn a_command_taking_no_argument_takes_what_follows_as_query() {
        assert_eq!(names(&typed("accounts")).len(), 4);
        assert!(names(&typed("open something")).is_empty());
    }

    #[test]
    fn select_closes_the_palette_and_runs_the_selected_command() {
        let mut palette = typed("budg");

        assert_eq!(
            press(&mut palette, "enter"),
            PaletteOutcome::Run(PaletteRun {
                name: "budgets",
                effect: "budgets",
                arguments: Vec::new(),
                verdict: Verdict::Run,
                arrived: false,
            })
        );
        assert!(!palette.is_open());
    }

    #[test]
    fn select_with_nothing_matching_closes_and_runs_nothing() {
        let mut palette = typed("zzzq");

        assert_eq!(press(&mut palette, "enter"), PaletteOutcome::Closed);

        assert!(!palette.is_open());
        assert!(palette.history().is_empty());
    }

    #[test]
    fn back_closes_the_palette() {
        let mut palette = typed("bud");

        assert_eq!(press(&mut palette, "esc"), PaletteOutcome::Closed);

        assert_eq!(view(&palette), None);
    }

    #[test]
    fn the_history_keeps_each_command_once_as_typed_newest_first() {
        let mut palette = palette();
        run(&mut palette, "budgets");
        run(&mut palette, "accounts delete Home Loan");
        run(&mut palette, "budgets");

        assert_eq!(palette.history(), ["budgets", "accounts delete Home Loan"]);
    }

    #[test]
    fn history_back_walks_older_and_clamps_at_the_oldest() {
        let mut palette = palette();
        run(&mut palette, "reports");
        run(&mut palette, "budgets");
        palette.open();

        press(&mut palette, "ctrl+r");
        assert_eq!(input(&palette), "budgets");
        press(&mut palette, "ctrl+r");
        assert_eq!(input(&palette), "reports");
        press(&mut palette, "ctrl+r");
        assert_eq!(input(&palette), "reports", "clamps at the oldest");
    }

    #[test]
    fn history_back_with_no_history_does_nothing() {
        let mut palette = typed("x");

        assert_eq!(press(&mut palette, "ctrl+r"), PaletteOutcome::Ignored);
        assert_eq!(input(&palette), "x");
    }

    #[test]
    fn an_edit_after_a_recall_starts_the_walk_again() {
        let mut palette = palette();
        run(&mut palette, "reports");
        run(&mut palette, "budgets");
        palette.open();
        press(&mut palette, "ctrl+r ctrl+r");

        press(&mut palette, "backspace ctrl+r");

        assert_eq!(input(&palette), "budgets");
    }

    #[test]
    fn the_history_outlives_each_session_and_a_new_one_opens_empty() {
        let mut palette = palette();
        run(&mut palette, "budgets");

        palette.open();

        assert_eq!(input(&palette), "");
        assert_eq!(palette.history(), ["budgets"]);
    }

    #[test]
    fn the_palette_follows_the_dialog_keys_rebound_under_keybindings() {
        let config = KeyBindingConfig::overriding(BACK, "ctrl+h")
            .and(SELECT, "ctrl+y")
            .and(NEXT_FIELD, "ctrl+t")
            .and(SELECT_NEXT, "ctrl+j");
        let mut palette = opened();
        type_text(&mut palette, "acc");

        press_under(&mut palette, &config, "ctrl+j");
        assert_eq!(selected(&palette), Some("accounts new"));
        press_under(&mut palette, &config, "down");
        assert_eq!(
            selected(&palette),
            Some("accounts new"),
            "down no longer steps"
        );
        press_under(&mut palette, &config, "ctrl+t");
        assert_eq!(input(&palette), "accounts new ");
        assert_eq!(
            press_under(&mut palette, &config, "esc"),
            PaletteOutcome::Ignored
        );
        assert!(matches!(
            press_under(&mut palette, &config, "ctrl+y"),
            PaletteOutcome::Run(_)
        ));

        palette.open();
        assert_eq!(
            press_under(&mut palette, &config, "ctrl+h"),
            PaletteOutcome::Closed
        );
    }

    #[test]
    fn history_back_follows_keybindings_and_frees_ctrl_r() {
        let config = KeyBindingConfig::overriding(HISTORY_BACK, "ctrl+b");
        let mut palette = palette();
        run(&mut palette, "budgets");
        palette.open();

        assert_eq!(
            press_under(&mut palette, &config, "ctrl+r"),
            PaletteOutcome::Ignored
        );
        press_under(&mut palette, &config, "ctrl+b");
        assert_eq!(input(&palette), "budgets");
    }

    #[test]
    fn the_footer_names_each_key_as_bound_now() {
        let defaults = model(&opened()).keys;
        assert_eq!(
            defaults,
            PaletteKeys {
                step_previous: "up".to_string(),
                step_next: "down".to_string(),
                complete: "tab".to_string(),
                run: "enter".to_string(),
                history: "ctrl+r".to_string(),
                close: "esc".to_string(),
            }
        );

        let rebound = view_under(
            &opened(),
            &KeyBindingConfig::overriding(HISTORY_BACK, "ctrl+b"),
        )
        .expect("the palette is open");
        assert_eq!(rebound.keys.history, "ctrl+b");
    }

    #[test]
    fn new_listings_relist_an_open_palette() {
        let mut palette = typed("dash");
        let mut rebound = listings();
        for listing in &mut rebound {
            if listing.effect == "dashboard" {
                listing.binding.chord = "g h".to_string();
            }
        }

        palette.set_listings(&rebound, true);

        let PaletteRow::Entry(row) = &model(&palette).rows[0] else {
            panic!("a filtered list has no headers");
        };
        assert_eq!(row.key, "g h");
    }

    #[test]
    fn each_description_is_resolved_once_per_set_listings_not_per_keystroke() {
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        fn counted() -> String {
            CALLS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            "goes somewhere".to_string()
        }
        let listed = vec![
            listing("dashboard", CommandGroup::Screens, counted, &[]),
            listing("accounts", CommandGroup::Screens, counted, &[]),
            listing("theme", CommandGroup::Settings, counted, &[]),
        ];
        let mut palette = test_palette(test_rule());

        palette.set_listings(&listed, true);
        assert_eq!(CALLS.load(std::sync::atomic::Ordering::SeqCst), 3);

        palette.open();
        type_text(&mut palette, "acc");
        assert_eq!(names(&palette), vec!["accounts"]);
        assert_eq!(CALLS.load(std::sync::atomic::Ordering::SeqCst), 3);
    }

    /// A palette listing `accounts delete [account]`, `budgets budget-category <category>
    /// [amount]` and `theme <theme>`, whose `values` Tab completes to.
    fn with_arguments(text: &str) -> TestPalette {
        palette_of(
            &[
                listing("theme", CommandGroup::Settings, plain, THEME),
                listing("accounts", CommandGroup::Accounts, plain, &[]),
                listing("accounts delete", CommandGroup::Accounts, plain, ACCOUNT),
                listing(
                    "budgets budget-category",
                    CommandGroup::Budgets,
                    plain,
                    CATEGORY_AMOUNT,
                ),
            ],
            text,
        )
    }

    fn signatures(palette: &TestPalette) -> Vec<String> {
        model(palette)
            .rows
            .into_iter()
            .filter_map(|row| match row {
                PaletteRow::Entry(entry) => Some(entry.signature),
                PaletteRow::Header(_) => None,
            })
            .collect()
    }

    #[test]
    fn each_row_signs_its_name_then_each_placeholder_bracketed_by_whether_it_is_optional() {
        let palette = with_arguments("");

        assert_eq!(
            signatures(&palette),
            [
                "theme <theme>",
                "accounts",
                "accounts delete [account]",
                "budgets budget-category <category> [amount]",
            ]
        );
    }

    #[test]
    fn the_status_line_shows_the_previews_once_the_input_names_a_command_before_one_is_typed() {
        assert_eq!(
            model(&with_arguments("budgets budget-category")).argument,
            Some("<category> dining \u{b7} [amount] 300.00".to_string())
        );
        assert_eq!(
            model(&with_arguments("budgets budget")).argument,
            None,
            "still the query"
        );
        assert_eq!(
            model(&with_arguments("accounts")).argument,
            None,
            "a Command taking no Argument resolves none"
        );
    }

    #[test]
    fn a_typed_argument_replaces_its_preview_and_the_last_keeps_its_spaces() {
        assert_eq!(
            model(&with_arguments("budgets budget-category groceries")).argument,
            Some("<category> groceries \u{b7} [amount] 300.00".to_string())
        );
        assert_eq!(
            model(&with_arguments("budgets budget-category groceries 450")).argument,
            Some("<category> groceries \u{b7} [amount] 450".to_string())
        );
        assert_eq!(
            model(&with_arguments("accounts delete Home Loan")).argument,
            Some("[account] Home Loan".to_string())
        );
    }

    #[test]
    fn the_status_line_shows_the_resolved_argument_then_a_cut_signature_else_the_keys() {
        let resting = model(&with_arguments("budgets bud"));
        assert_eq!(resting.status(false), None, "the keys");
        assert_eq!(
            resting.status(true),
            Some("budgets budget-category <category> [amount]".to_string()),
            "the cut signature in full"
        );

        let naming = model(&with_arguments("budgets budget-category dining"));
        assert_eq!(
            naming.status(true),
            Some("<category> dining \u{b7} [amount] 300.00".to_string()),
            "the resolved Argument wins over the cut"
        );
        assert_eq!(
            naming.status(false),
            Some("<category> dining \u{b7} [amount] 300.00".to_string())
        );
    }

    #[test]
    fn the_name_column_fits_the_widest_signature_up_to_its_maximum() {
        assert_eq!(fit_name_column([40.0, 90.0, 60.0], 120.0), 90.0);
        assert_eq!(
            fit_name_column([40.0, 150.0], 120.0),
            120.0,
            "a wider signature is cut to the maximum"
        );
        assert_eq!(fit_name_column(Vec::<f32>::new(), 120.0), 0.0);
    }

    #[test]
    fn tab_completes_a_typed_argument_to_the_first_value_it_begins_ignoring_case() {
        let mut palette = with_arguments("theme GRU");
        press(&mut palette, "tab");
        assert_eq!(input(&palette), "theme Gruvbox");

        let mut palette = with_arguments("theme n");
        press(&mut palette, "tab");
        assert_eq!(input(&palette), "theme nord");
    }

    #[test]
    fn tab_with_no_value_to_complete_to_fills_the_name_as_before() {
        let mut palette = with_arguments("theme x");
        press(&mut palette, "tab");
        assert_eq!(input(&palette), "theme x", "no value begins `x`");

        let mut palette = with_arguments("accounts delete Ho");
        press(&mut palette, "tab");
        assert_eq!(
            input(&palette),
            "accounts delete Ho",
            "a record Argument has no values"
        );

        let mut palette = with_arguments("theme ");
        press(&mut palette, "tab");
        assert_eq!(input(&palette), "theme ", "nothing typed to complete");
    }

    fn listed(name: &'static str, chord: &'static str) -> KeyBound<'static> {
        KeyBound {
            command: name,
            chord,
            palette: Palette::Listed {
                name,
                description: plain,
                arguments: &[],
                aliases: &[],
            },
            not_yet_built: false,
        }
    }

    #[test]
    fn a_listing_marked_not_yet_built_is_unavailable_not_yet_built_whatever_its_effect_says() {
        let marked = KeyBound {
            not_yet_built: true,
            ..listed("accounts deactivate", "a")
        };
        let listings = [
            Listing::of(marked, CommandGroup::Accounts, "deactivate"),
            Listing::of(listed("accounts new", "n"), CommandGroup::Accounts, "new"),
        ];
        assert!(
            listings[0].binding.not_yet_built,
            "the listing carries the mark"
        );
        let mapped = listings[0].clone().map_effect(|effect| effect.len());
        assert!(
            mapped.binding.not_yet_built,
            "mapping the effect keeps the mark"
        );

        let availability = Availability {
            not_yet_built: |_: &&str| false,
            needs_ledger: |_: &&str| true,
            placeholder: |_| false,
        };
        for ledger_open in [true, false] {
            let built = list_entries(&listings, availability, ledger_open);
            assert_eq!(built[0].unavailable, Some(Unavailable::NotYetBuilt));
            assert_eq!(
                built[1].unavailable,
                (!ledger_open).then_some(Unavailable::NoOpenLedger)
            );
        }
    }

    /// A Client that has built every Command, none needing a Ledger.
    fn no_rule<E>() -> Availability<E> {
        Availability {
            not_yet_built: |_| false,
            needs_ledger: |_| false,
            placeholder: |_| false,
        }
    }

    /// What every test palette is built with: `edit`, `other` and `close` need a Ledger, `cash`
    /// isn't built.
    fn test_rule() -> Availability<&'static str> {
        Availability {
            not_yet_built: |effect| *effect == "cash",
            needs_ledger: |effect| matches!(*effect, "edit" | "other" | "close"),
            placeholder: |noun| noun == Noun::Cash,
        }
    }

    /// A Client that has built nothing named `unbuilt`, whose `needs` and `unbuilt` need a Ledger.
    fn ordering_rule() -> Availability<&'static str> {
        Availability {
            not_yet_built: |effect| *effect == "unbuilt",
            needs_ledger: |effect| matches!(*effect, "needs" | "unbuilt"),
            placeholder: |_| false,
        }
    }

    /// Why `effect` can't run, as a hidden key whose binding is `marked` or not, under
    /// [`ordering_rule`] with a Ledger open or not.
    fn ordered(effect: &'static str, marked: bool, ledger_open: bool) -> Option<Unavailable> {
        let mut palette = test_palette(ordering_rule());
        palette.set_listings(&[], ledger_open);
        palette
            .availability(&effect, Some(&hidden_binding("x", marked)))
            .map(|(_, reason)| reason)
    }

    #[test]
    fn a_bindings_mark_wins_over_everything() {
        for effect in ["free", "needs", "unbuilt"] {
            for ledger_open in [true, false] {
                assert_eq!(
                    ordered(effect, true, ledger_open),
                    Some(Unavailable::NotYetBuilt),
                    "{effect}, ledger open {ledger_open}"
                );
            }
        }
    }

    #[test]
    fn not_yet_built_wins_over_no_ledger_open() {
        for ledger_open in [true, false] {
            assert_eq!(
                ordered("unbuilt", false, ledger_open),
                Some(Unavailable::NotYetBuilt),
                "ledger open {ledger_open}"
            );
        }
    }

    #[test]
    fn a_command_needing_a_ledger_is_unavailable_only_with_none_open() {
        assert_eq!(
            ordered("needs", false, false),
            Some(Unavailable::NoOpenLedger)
        );
        assert_eq!(ordered("needs", false, true), None);
        assert_eq!(ordered("free", false, false), None);
    }

    fn hidden_binding(chord: &str, not_yet_built: bool) -> PageBinding {
        PageBinding {
            command: "x",
            chord: chord.to_string(),
            palette: Palette::Hidden,
            not_yet_built,
        }
    }

    /// A palette listing a marked `deactivate`, `new`, and `edit`, which needs a Ledger, with
    /// `ledger_open` as given.
    fn availability_palette(ledger_open: bool) -> PalettePresenter<&'static str> {
        let marked = KeyBound {
            not_yet_built: true,
            ..listed("accounts deactivate", "a")
        };
        let listings = [
            Listing::of(marked, CommandGroup::Accounts, "deactivate"),
            Listing::of(listed("accounts new", "n"), CommandGroup::Accounts, "new"),
            Listing::of(listed("accounts edit", "e"), CommandGroup::Accounts, "edit"),
        ];
        let mut palette = test_palette(test_rule());
        palette.set_listings(&listings, ledger_open);
        palette
    }

    #[test]
    fn entries_lists_the_listings_in_group_order_each_with_its_availability() {
        let marked = KeyBound {
            not_yet_built: true,
            ..listed("accounts deactivate", "a")
        };
        let listings = [
            Listing::of(listed("accounts edit", "e"), CommandGroup::Accounts, "edit"),
            Listing {
                group: CommandGroup::Ledger,
                binding: hidden_binding("", false),
                effect: "move",
            },
            Listing::of(marked, CommandGroup::Accounts, "deactivate"),
            Listing::of(listed("open", "o"), CommandGroup::Ledger, "open"),
        ];
        let mut palette = test_palette(test_rule());
        palette.set_listings(&listings, false);

        let listed_entries: Vec<_> = palette
            .entries()
            .iter()
            .map(|entry| (entry.name, entry.group, entry.unavailable))
            .collect();
        assert_eq!(
            listed_entries,
            vec![
                ("open", CommandGroup::Ledger, None),
                (
                    "accounts edit",
                    CommandGroup::Accounts,
                    Some(Unavailable::NoOpenLedger)
                ),
                (
                    "accounts deactivate",
                    CommandGroup::Accounts,
                    Some(Unavailable::NotYetBuilt)
                ),
            ],
            "the hidden binding is left out; the rest sit in group order, each with its availability"
        );
    }

    fn not_yet_built_titled(title: &str) -> Verdict {
        Verdict::NotYetBuilt {
            title: title.to_string(),
        }
    }

    #[test]
    fn verdict_runs_a_command_that_can_run_whatever_the_binding_says() {
        let palette = availability_palette(false);
        assert_eq!(
            palette.verdict(&"new", Some(&hidden_binding("n", true))),
            Verdict::Run,
            "a listed effect that can run runs whatever the binding says"
        );
        assert_eq!(
            availability_palette(true).verdict(&"edit", None),
            Verdict::Run,
            "with a Ledger open"
        );
        assert_eq!(
            availability_palette(true).verdict(&"other", Some(&hidden_binding("x", false))),
            Verdict::Run
        );
    }

    #[test]
    fn verdict_refuses_one_needing_a_ledger_with_none_open_listed_or_not() {
        let palette = availability_palette(false);
        assert_eq!(
            palette.verdict(&"edit", Some(&hidden_binding("e", false))),
            Verdict::Refuse
        );
        assert_eq!(
            palette.verdict(&"other", Some(&hidden_binding("x", false))),
            Verdict::Refuse
        );
    }

    #[test]
    fn verdict_shows_the_placeholder_of_a_screen_the_client_draws_one_for() {
        for ledger_open in [true, false] {
            assert_eq!(
                availability_palette(ledger_open)
                    .verdict(&"cash", Some(&hidden_binding("c", false))),
                Verdict::Placeholder(Noun::Cash),
                "ledger open {ledger_open}"
            );
        }
    }

    #[test]
    fn verdict_opens_not_yet_built_titled_by_its_name_else_its_chord_where_no_placeholder_is_drawn()
    {
        let palette = availability_palette(true);
        assert_eq!(
            palette.verdict(&"deactivate", None),
            not_yet_built_titled("accounts deactivate"),
            "a listed entry is titled by its name"
        );
        assert_eq!(
            palette.verdict(&"other", Some(&hidden_binding("x", true))),
            not_yet_built_titled("x"),
            "an unlisted key is titled by its chord"
        );
        assert_eq!(
            palette.verdict(&"reports", Some(&hidden_binding("r", true))),
            not_yet_built_titled("r"),
            "Reports shows, but the Client draws no placeholder for it"
        );
    }

    #[test]
    fn verdict_runs_with_neither_an_entry_nor_a_binding() {
        assert_eq!(
            availability_palette(false).verdict(&"other", None),
            Verdict::Run
        );
        assert_eq!(
            availability_palette(false).verdict(&"cash", None),
            Verdict::Run
        );
    }

    #[test]
    fn verdict_on_a_repeated_names_later_listed_binding_is_titled_by_its_own_name() {
        let mut palette = test_palette(no_rule());
        palette.set_listings(
            &[Listing::of(
                listed("accounts new", "n"),
                CommandGroup::Accounts,
                "new",
            )],
            true,
        );
        let later = PageBinding {
            command: "new_again",
            chord: "m".to_string(),
            palette: Palette::Listed {
                name: "accounts new",
                description: plain,
                arguments: &[],
                aliases: &[],
            },
            not_yet_built: true,
        };
        assert_eq!(
            palette.verdict(&"new_again", Some(&later)),
            not_yet_built_titled("accounts new")
        );
    }

    #[test]
    fn select_carries_the_verdict_of_a_command_not_yet_built() {
        let marked = KeyBound {
            not_yet_built: true,
            ..listed("accounts deactivate", "a")
        };
        let mut palette = test_palette(test_rule());
        palette.set_listings(
            &[
                Listing::of(listed("cash", "g c"), CommandGroup::Screens, "cash"),
                Listing::of(marked, CommandGroup::Accounts, "deactivate"),
            ],
            true,
        );
        for (typed, verdict) in [
            ("cash", Verdict::Placeholder(Noun::Cash)),
            (
                "accounts deactivate",
                not_yet_built_titled("accounts deactivate"),
            ),
        ] {
            palette.open();
            edit(&mut palette, TextEdit::Paste(typed.to_string()));
            let PaletteOutcome::Run(run) = press(&mut palette, "enter") else {
                panic!("{typed} runs");
            };
            assert_eq!(run.verdict, verdict, "{typed}");
        }
    }

    /// A Client's Settings page, as far as the module key tests need one.
    type ModuleEffect = PaletteEffect<(), ClientCommand<()>>;

    /// A palette over Client Commands with a Ledger open or not: Balance checks' are not yet built
    /// and drawn as its placeholder, and Bills' need a Ledger.
    fn module_palette(ledger_open: bool) -> PalettePresenter<ModuleEffect> {
        let mut palette = PalettePresenter::new(Availability {
            not_yet_built: |effect: &ModuleEffect| {
                matches!(
                    effect,
                    PaletteEffect::Client {
                        effect: ClientCommand::Module {
                            page: ActiveView::Placeholder(_),
                            ..
                        },
                        ..
                    }
                )
            },
            needs_ledger: |_| true,
            placeholder: |noun| noun == Noun::BalanceChecks,
        });
        palette.set_listings(&[], ledger_open);
        palette
    }

    #[test]
    fn module_key_verdict_answers_each_verdict_for_the_key_on_its_page() {
        let open = module_palette(true);
        assert_eq!(
            open.module_key_verdict(ActiveView::Bills, &hidden_binding("n", false)),
            Verdict::Run
        );
        assert_eq!(
            module_palette(false)
                .module_key_verdict(ActiveView::Bills, &hidden_binding("n", false)),
            Verdict::Refuse
        );
        assert_eq!(
            open.module_key_verdict(
                ActiveView::Placeholder(Noun::BalanceChecks),
                &hidden_binding("n", false)
            ),
            Verdict::Placeholder(Noun::BalanceChecks)
        );
        assert_eq!(
            open.module_key_verdict(ActiveView::Bills, &hidden_binding("d", true)),
            not_yet_built_titled("d"),
            "Bills shows, but the Client draws no placeholder for it"
        );
    }

    #[test]
    fn list_entries_lists_the_groups_in_order_each_in_the_order_given_without_hidden_bindings() {
        let hidden = KeyBound {
            command: "move_down",
            chord: "j",
            palette: Palette::Hidden,
            not_yet_built: false,
        };
        let built = list_entries(
            &[
                Listing::of(listed("reports", "g r"), CommandGroup::Reports, "reports"),
                Listing::of(listed("open", ""), CommandGroup::Ledger, "open"),
                Listing::of(hidden, CommandGroup::Ledger, "move"),
                Listing::of(listed("accounts", ""), CommandGroup::Accounts, "accounts"),
                Listing::of(listed("close", ""), CommandGroup::Ledger, "close"),
            ],
            no_rule(),
            true,
        );

        let names: Vec<_> = built.iter().map(|entry| entry.name).collect();
        assert_eq!(names, ["open", "close", "accounts", "reports"]);
        assert_eq!(built[0].key, None, "an empty chord is unbound");
        assert_eq!(built[3].key.as_deref(), Some("g r"));
    }

    #[test]
    fn list_entries_heads_each_entry_with_its_groups_message_and_asks_its_availability() {
        let built = list_entries(
            &[
                Listing::of(listed("help", "?"), CommandGroup::Navigation, "help"),
                Listing::of(listed("close", ""), CommandGroup::Ledger, "close"),
            ],
            Availability {
                not_yet_built: |_| false,
                needs_ledger: |effect| *effect == "close",
                placeholder: |_| false,
            },
            false,
        );

        assert_eq!(built[0].group, CommandGroup::Ledger);
        assert_eq!(built[0].unavailable, Some(Unavailable::NoOpenLedger));
        assert_eq!(built[1].group, CommandGroup::Navigation);
        assert_eq!(built[1].unavailable, None);
    }

    #[test]
    fn a_global_command_sits_under_the_ledgers_the_toasts_its_nouns_or_navigation() {
        assert_eq!(
            CommandGroup::of_command(ShellCommand::Close),
            CommandGroup::Ledger
        );
        assert_eq!(
            CommandGroup::of_command(ShellCommand::ToastsToggle),
            CommandGroup::Toasts
        );
        assert_eq!(
            CommandGroup::of_command(ShellCommand::Jump(Noun::Bills)),
            CommandGroup::Bills
        );
        assert_eq!(
            CommandGroup::of_command(ShellCommand::Jump(Noun::Cash)),
            CommandGroup::Screens
        );
        assert_eq!(
            CommandGroup::of_command(ShellCommand::Help),
            CommandGroup::Navigation
        );
    }

    #[test]
    fn a_pages_commands_sit_under_its_nouns_group_or_its_settings_pages() {
        let settings = |page: u8| {
            if page == 0 {
                CommandGroup::Units
            } else {
                CommandGroup::Settings
            }
        };
        assert_eq!(
            CommandGroup::of_view(ActiveView::Import, settings),
            CommandGroup::Transactions
        );
        assert_eq!(
            CommandGroup::of_view(ActiveView::Dashboard, settings),
            CommandGroup::Screens
        );
        assert_eq!(
            CommandGroup::of_view(ActiveView::Placeholder(Noun::BalanceChecks), settings),
            CommandGroup::BalanceChecks
        );
        assert_eq!(
            CommandGroup::of_view(ActiveView::Settings(0), settings),
            CommandGroup::Units
        );
        assert_eq!(
            CommandGroup::of_view(ActiveView::Settings(1), settings),
            CommandGroup::Settings
        );
    }

    #[test]
    fn the_global_listings_are_the_global_keymaps_listed_commands_with_their_live_keys() {
        let config = KeyBindingConfig::overriding("jump_dashboard", "g h");
        let listings = global_listings(&config);
        let dashboard = listings
            .iter()
            .find(|listing| listing.effect == ShellCommand::Jump(Noun::Dashboard))
            .expect("the Dashboard's jump is listed");
        assert_eq!(dashboard.binding.chord, "g h");
        assert_eq!(dashboard.group, CommandGroup::Screens);
        assert!(
            listings
                .iter()
                .all(|listing| matches!(listing.binding.palette, Palette::Listed { .. })),
            "a hidden binding is listed"
        );
        assert!(
            listings
                .iter()
                .all(|listing| !matches!(listing.effect, ShellCommand::Move(_))),
            "movement is listed"
        );
    }

    #[test]
    fn every_group_has_a_header() {
        for group in [
            CommandGroup::Ledger,
            CommandGroup::Navigation,
            CommandGroup::Toasts,
            CommandGroup::Screens,
            CommandGroup::Settings,
            CommandGroup::Colour,
            CommandGroup::Accounts,
            CommandGroup::Institutions,
            CommandGroup::Units,
            CommandGroup::Categories,
            CommandGroup::Tags,
            CommandGroup::Payees,
            CommandGroup::Transactions,
            CommandGroup::BalanceChecks,
            CommandGroup::Bills,
            CommandGroup::Budgets,
            CommandGroup::Documents,
            CommandGroup::Inventory,
            CommandGroup::Reports,
        ] {
            assert!(!group.header().is_empty(), "{group:?}");
        }
    }

    /// The palette over `listings` with a Ledger open, opened, with `text` typed.
    fn palette_of(listings: &[Listing<&'static str>], text: &str) -> TestPalette {
        let mut palette = listing_under(listings, true);
        palette.open();
        type_text(&mut palette, text);
        palette
    }

    fn aliased() -> Vec<Listing<&'static str>> {
        vec![
            listing("settings general", CommandGroup::Settings, plain, &[]),
            aliasing(
                listing("settings tags", CommandGroup::Settings, plain, &[]),
                &["tags settings"],
            ),
            listing("tags", CommandGroup::Tags, plain, &[]),
        ]
    }

    #[test]
    fn an_alias_matches_and_runs_its_command_and_is_never_a_row() {
        let mut palette = palette_of(&aliased(), "tags sett");
        assert_eq!(names(&palette), ["settings tags"]);

        assert_eq!(
            press(&mut palette, "enter"),
            PaletteOutcome::Run(PaletteRun {
                name: "settings tags",
                effect: "settings tags",
                arguments: Vec::new(),
                verdict: Verdict::Run,
                arrived: false,
            })
        );

        let resting = palette_of(&aliased(), "");
        assert!(!names(&resting).contains(&"tags settings"));
        assert_eq!(model(&resting).total, 3);
    }

    #[test]
    fn a_name_typed_whole_outranks_an_alias_that_starts_with_it() {
        let palette = palette_of(&aliased(), "tags");

        assert_eq!(names(&palette)[..2], ["tags", "settings tags"]);
    }

    #[test]
    fn an_alias_takes_its_commands_arguments() {
        let delete = aliasing(
            listing("accounts delete", CommandGroup::Accounts, plain, ACCOUNT),
            &["accounts remove"],
        );
        let mut palette = palette_of(&[delete], "accounts remove Home Loan");

        assert_eq!(
            model(&palette).argument,
            Some("[account] Home Loan".to_string())
        );
        assert_eq!(
            press(&mut palette, "enter"),
            PaletteOutcome::Run(PaletteRun {
                name: "accounts delete",
                effect: "accounts delete",
                arguments: vec![ArgumentValue::Text("Home Loan".to_string())],
                verdict: Verdict::Run,
                arrived: false,
            })
        );
    }

    /// `open` and `close` with no Ledger open, so the rule makes `close` Unavailable, opened with
    /// `text` typed.
    fn with_close_unavailable(text: &str) -> TestPalette {
        let mut palette = listing_under(
            &[
                listing("open", CommandGroup::Ledger, plain, &[]),
                listing("close", CommandGroup::Ledger, plain, &[]),
            ],
            false,
        );
        palette.open();
        type_text(&mut palette, text);
        palette
    }

    #[test]
    fn select_on_an_unavailable_command_is_ignored_and_the_palette_stays_open() {
        let mut palette = with_close_unavailable("cl");

        assert_eq!(press(&mut palette, "enter"), PaletteOutcome::Ignored);
        assert!(palette.is_open());
        assert!(palette.history().is_empty());
    }

    #[test]
    fn select_on_a_command_not_yet_built_runs_it_and_its_row_stays_muted() {
        let mut palette = palette_of(
            &[not_yet_built(listing(
                "cash",
                CommandGroup::Screens,
                plain,
                &[],
            ))],
            "",
        );
        assert_eq!(
            model(&palette).status(false),
            Some("unavailable \u{2014} not yet built".to_string())
        );

        assert_eq!(
            press(&mut palette, "enter"),
            PaletteOutcome::Run(PaletteRun {
                name: "cash",
                effect: "cash",
                arguments: Vec::new(),
                verdict: Verdict::Placeholder(Noun::Cash),
                arrived: false,
            })
        );
        assert!(!palette.is_open());
    }

    #[test]
    fn an_unavailable_row_is_listed_selectable_and_its_reason_leads_the_status_line() {
        let mut palette = with_close_unavailable("");
        let close = model(&palette)
            .rows
            .into_iter()
            .find_map(|row| match row {
                PaletteRow::Entry(entry) if entry.name == "close" => Some(entry),
                _ => None,
            })
            .expect("close is listed");
        assert_eq!(close.unavailable, Some(Unavailable::NoOpenLedger));
        assert_eq!(model(&palette).status(false), None, "`open` is selected");

        press(&mut palette, "down");

        assert_eq!(selected(&palette), Some("close"));
        assert_eq!(
            model(&palette).status(true),
            Some("unavailable \u{2014} No Ledger open".to_string()),
            "before a cut signature"
        );
        assert_eq!(
            Unavailable::NotYetBuilt.reason(),
            "not yet built".to_string()
        );
    }

    #[test]
    fn the_footer_hints_every_key_at_rest_then_only_those_still_meaningful_beside_a_status() {
        use PaletteHint::{Close, Complete, History, Run, Select};

        let resting = model(&with_arguments("budgets bud"));
        assert_eq!(
            resting.hints(false),
            &[Select, Complete, Run, History, Close],
            "no status: every key"
        );
        assert_eq!(
            resting.hints(true),
            &[Complete, Run, Close],
            "a cut signature on the status line"
        );

        let mut palette = with_close_unavailable("");
        press(&mut palette, "down");
        assert_eq!(selected(&palette), Some("close"));
        assert_eq!(
            model(&palette).hints(false),
            &[Select, History, Close],
            "an Unavailable row neither completes nor runs"
        );
    }

    fn typed_row(
        name: &'static str,
        signature: &str,
        matched: Option<Range<usize>>,
        unavailable: Option<Unavailable>,
    ) -> PaletteEntryRow {
        PaletteEntryRow {
            name,
            signature: signature.to_string(),
            matched,
            key: "\u{2014}".to_string(),
            description: String::new(),
            selected: false,
            hovered: false,
            unavailable,
        }
    }

    #[test]
    fn a_row_is_typed_after_its_colon_with_the_match_shifted_past_it() {
        let row = typed_row(
            "budgets budget-category",
            "budgets budget-category <category> [amount]",
            Some(8..14),
            None,
        );
        assert_eq!(row.typed(), ":budgets budget-category <category> [amount]");
        assert_eq!(row.typed_matched(), Some(9..15));
        assert_eq!(&row.typed()[9..15], "budget");
        assert_eq!(row.typed_name_end(), 24);
        assert_eq!(&row.typed()[24..], " <category> [amount]");
    }

    #[test]
    fn a_row_is_shaded_for_the_hover_only_when_hovered_and_not_selected() {
        let mut row = typed_row("close", "close", None, None);
        assert!(!row.shaded(), "a row at rest is not shaded");

        row.hovered = true;
        assert!(row.shaded(), "a hovered row is shaded");

        row.selected = true;
        assert!(
            !row.shaded(),
            "the selected row under the pointer is not shaded"
        );

        row.hovered = false;
        assert!(
            !row.shaded(),
            "a selected row off the pointer is not shaded"
        );
    }

    #[test]
    fn an_unavailable_row_picks_nothing_out_and_a_row_at_rest_has_no_match() {
        let unavailable = typed_row(
            "close",
            "close",
            Some(0..2),
            Some(Unavailable::NoOpenLedger),
        );
        assert_eq!(unavailable.typed_matched(), None);
        assert_eq!(unavailable.typed(), ":close");
        assert_eq!(unavailable.typed_name_end(), 6);

        assert_eq!(
            typed_row("close", "close", None, None).typed_matched(),
            None
        );
    }

    #[test]
    fn the_typed_name_ends_in_bytes_after_a_name_wider_than_its_characters() {
        let row = typed_row("caf\u{e9}", "caf\u{e9} [amount]", Some(2..5), None);
        assert_eq!(row.typed_name_end(), 6, "`:` and five bytes of name");
        assert_eq!(&row.typed()[..row.typed_name_end()], ":caf\u{e9}");
        assert_eq!(row.typed_matched(), Some(3..6));
    }

    #[test]
    fn the_columns_are_sized_over_every_match_including_those_outside_the_window() {
        let mut listings = twelve_rows();
        let mut last = listing("zz-widest-name", CommandGroup::Budgets, plain, &[]);
        last.binding.chord = "g z z".to_string();
        listings.push(last);
        let mut palette = palette_of(&listings, "");
        palette.set_capacity(4);

        let top = model(&palette);
        assert!(top.more_below > 0, "the widest row is below the window");
        assert_eq!(top.columns.widest_typed, ":zz-widest-name");
        assert_eq!(top.columns.widest_key, "g z z");
        assert_eq!(
            top.columns.every_typed.len(),
            listings.len(),
            "one typed signature per match, in view or not"
        );
        assert!(
            top.columns
                .every_typed
                .contains(&":zz-widest-name".to_string()),
            "the match below the window is listed"
        );

        type_text(&mut palette, "a1");
        let filtered = model(&palette);
        assert_eq!(filtered.columns.widest_typed, ":a1");
        assert_eq!(filtered.columns.every_typed, vec![":a1".to_string()]);
        assert_eq!(
            filtered.columns.widest_key, "\u{2014}",
            "an unbound key draws a dash"
        );
    }

    /// Ten Commands under two groups, a header each: twelve rows.
    fn twelve_rows() -> Vec<Listing<&'static str>> {
        const NAMES: [&str; 10] = ["a1", "a2", "a3", "a4", "a5", "b1", "b2", "b3", "b4", "b5"];
        NAMES
            .iter()
            .map(|name| {
                listing(
                    name,
                    if name.starts_with('a') {
                        CommandGroup::Accounts
                    } else {
                        CommandGroup::Budgets
                    },
                    plain,
                    &[],
                )
            })
            .collect()
    }

    /// The view model with every row built, `window` the ones in view, for a test of where the
    /// window sits.
    fn every_row(palette: &TestPalette) -> PaletteViewModel {
        let config = KeyBindingConfig::default();
        palette
            .view_model_every_row(
                &palette_keymap(&config),
                &crate::dialog::dialog_keymap(&config),
            )
            .expect("the palette is open")
    }

    fn windowed(capacity: usize) -> TestPalette {
        let mut palette = palette_of(&twelve_rows(), "");
        palette.set_capacity(capacity);
        palette
    }

    #[test]
    fn a_list_that_fits_shows_every_row_with_no_thumb_and_nothing_below() {
        let palette = windowed(12);
        let model = model(&palette);

        assert_eq!(model.window, 0..12);
        assert_eq!(model.visible_rows().len(), 12);
        assert_eq!(model.more_below, 0);
        assert_eq!(model.thumb, None);
    }

    #[test]
    fn an_overflowing_list_shows_the_capacitys_rows_counts_the_commands_below_and_sizes_the_thumb()
    {
        let palette = windowed(4);
        let model = model(&palette);

        assert_eq!(model.window, 0..4);
        assert_eq!(
            model.visible_rows()[0],
            PaletteRow::Header(CommandGroup::Accounts.header())
        );
        assert_eq!(model.more_below, 7, "a4, a5 and b1 to b5");
        assert_eq!(
            model.thumb,
            Some(Thumb {
                offset: 0.0,
                length: 4.0 / 12.0,
            })
        );
    }

    #[test]
    fn the_window_follows_the_selection_down_and_shows_a_groups_header_on_the_way_up() {
        let mut palette = windowed(4);

        press(&mut palette, "down down down down");
        assert_eq!(selected(&palette), Some("a5"));
        assert_eq!(
            every_row(&palette).window,
            2..6,
            "a5 is the last row in view"
        );

        press(&mut palette, "down");
        assert_eq!(selected(&palette), Some("b1"));
        assert_eq!(every_row(&palette).window, 4..8, "b1 below its header");
        assert_eq!(every_row(&palette).more_below, 4);
        assert_eq!(
            every_row(&palette).thumb,
            Some(Thumb {
                offset: 4.0 / 12.0,
                length: 4.0 / 12.0,
            })
        );

        press(&mut palette, "down down down down");
        assert_eq!(every_row(&palette).window, 8..12);
        assert_eq!(every_row(&palette).more_below, 0);

        press(&mut palette, "up up up up");
        assert_eq!(selected(&palette), Some("b1"));
        assert_eq!(
            every_row(&palette).window,
            6..10,
            "its header comes into view"
        );
    }

    #[test]
    fn typing_brings_the_window_back_to_the_first_match() {
        let mut palette = windowed(4);
        press(&mut palette, "down down down down down down");

        type_text(&mut palette, "b");

        assert_eq!(every_row(&palette).window, 0..4);
        assert_eq!(selected(&palette), Some("b1"));
    }

    #[test]
    fn the_input_is_matched_once_per_change_to_its_text_not_per_move_or_render() {
        let mut presenter = listing_under(&twelve_rows(), true);
        presenter.set_capacity(4);
        presenter.open();
        let keymap = palette_keymap(&KeyBindingConfig::default());
        let dialog = crate::dialog::dialog_keymap(&KeyBindingConfig::default());
        let rematched = |presenter: &PalettePresenter<_>| {
            presenter
                .session
                .as_ref()
                .expect("the palette is open")
                .rematched
        };
        assert_eq!(rematched(&presenter), 1, "on opening");

        presenter.key("down", &keymap, &dialog);
        presenter.key("down", &keymap, &dialog);
        presenter.view_model(&keymap, &dialog);
        presenter.view_model(&keymap, &dialog);
        presenter.edit(TextEdit::Left { extend: false });
        assert_eq!(
            rematched(&presenter),
            1,
            "a move or a render matches nothing"
        );

        presenter.edit(TextEdit::Insert('b'));
        assert_eq!(rematched(&presenter), 2, "the text changed");
        assert_eq!(
            presenter
                .session
                .as_ref()
                .map(|session| session.matches.len()),
            Some(5),
            "b1 to b5"
        );

        presenter.key("down", &keymap, &dialog);
        presenter.view_model(&keymap, &dialog);
        assert_eq!(rematched(&presenter), 2);
    }

    #[test]
    fn only_the_rows_in_view_are_built_and_the_counts_below_and_the_thumb_hold() {
        let mut palette = windowed(4);
        press(&mut palette, "down down down down down");
        let model = model(&palette);
        let every = every_row(&palette);

        assert!(model.rows.len() <= 4, "the capacity, headers counted");
        assert_eq!(model.window, 0..model.rows.len());
        assert_eq!(model.visible_rows(), every.visible_rows());
        assert_eq!(model.more_below, 4, "b2 to b5");
        assert_eq!(model.more_below, every.more_below);
        assert_eq!(model.thumb, every.thumb);
        assert_eq!(model.match_count, 10);
        assert_eq!(selected(&palette), Some("b1"));
        assert_eq!(
            model.selected_row.and_then(|row| model.rows.get(row)),
            every.selected_row.and_then(|row| every.rows.get(row)),
            "the selected row is counted from the first in view"
        );
    }

    fn tag_preview() -> String {
        "Holiday".to_string()
    }

    /// `accounts delete [account]` naming an Account, and `tags merge <tag> <into>` naming two
    /// Tags, so a name with spaces comes before another Argument.
    const ACCOUNT_RECORD: &[Argument] = &[Argument {
        placeholder: "account",
        optional: true,
        preview: account_preview,
        values: &[],
        record: Some(RecordKind::Account),
    }];

    const TAG_INTO: &[Argument] = &[
        Argument {
            placeholder: "tag",
            optional: false,
            preview: tag_preview,
            values: &[],
            record: Some(RecordKind::Tag),
        },
        Argument {
            placeholder: "into",
            optional: false,
            preview: tag_preview,
            values: &[],
            record: Some(RecordKind::Tag),
        },
    ];

    fn row(n: u32) -> RowID {
        lib_core::AccountId::seed(n).row_id()
    }

    const HOME_LOAN: u32 = 1;
    const HOLIDAY_FUND: u32 = 2;
    const WORK_TRIP: u32 = 3;
    const TRAVEL: u32 = 4;

    /// The open Ledger's records, out of name order, as a store may hold them.
    struct Records;

    impl PaletteRecords for Records {
        fn palette_records(&self, kind: RecordKind) -> Vec<(String, RowID)> {
            let named = |rows: &[(&str, u32)]| {
                rows.iter()
                    .map(|(name, n)| ((*name).to_string(), row(*n)))
                    .collect()
            };
            match kind {
                RecordKind::Account => named(&[
                    ("Home Loan", HOME_LOAN),
                    ("ANZ Everyday", 5),
                    ("Holiday Fund", HOLIDAY_FUND),
                ]),
                RecordKind::Tag => named(&[("Travel", TRAVEL), ("Work trip", WORK_TRIP)]),
                _ => Vec::new(),
            }
        }
    }

    fn with_records(text: &str) -> TestPalette {
        let mut palette = listing_under(
            &[
                listing(
                    "accounts delete",
                    CommandGroup::Accounts,
                    plain,
                    ACCOUNT_RECORD,
                ),
                listing("tags merge", CommandGroup::Tags, plain, TAG_INTO),
            ],
            true,
        );
        palette.set_records(Some(Rc::new(Records)));
        palette.open();
        type_text(&mut palette, text);
        palette
    }

    fn ran(name: &'static str, arguments: Vec<ArgumentValue>) -> PaletteOutcome<&'static str> {
        PaletteOutcome::Run(PaletteRun {
            name,
            effect: name,
            arguments,
            verdict: Verdict::Run,
            arrived: false,
        })
    }

    #[test]
    fn tab_completes_a_record_argument_to_the_first_name_in_name_order_it_begins() {
        let mut palette = with_records("accounts delete ho");
        press(&mut palette, "tab");
        assert_eq!(
            input(&palette),
            "accounts delete Holiday Fund",
            "Holiday Fund sorts before Home Loan"
        );

        let mut palette = with_records("accounts delete HOME");
        press(&mut palette, "tab");
        assert_eq!(input(&palette), "accounts delete Home Loan");

        let mut palette = with_records("accounts delete zz");
        press(&mut palette, "tab");
        assert_eq!(input(&palette), "accounts delete zz", "no name begins `zz`");
    }

    #[test]
    fn enter_runs_with_the_id_of_the_record_named_exactly_ignoring_case() {
        let mut palette = with_records("accounts delete home loan");

        assert_eq!(
            press(&mut palette, "enter"),
            ran(
                "accounts delete",
                vec![ArgumentValue::Record(row(HOME_LOAN))]
            )
        );
        assert_eq!(
            palette.history().first().map(String::as_str),
            Some("accounts delete home loan"),
            "the history keeps it as typed"
        );
    }

    #[test]
    fn a_record_argument_left_out_runs_with_no_value() {
        let mut palette = with_records("accounts delete");

        assert_eq!(press(&mut palette, "enter"), ran("accounts delete", vec![]));
    }

    #[test]
    fn a_name_matching_no_record_is_refused_on_the_status_line_and_nothing_runs() {
        for typed in ["accounts delete Home", "accounts delete Rainy Day"] {
            let mut palette = with_records(typed);
            let name = typed.trim_start_matches("accounts delete ");

            assert_eq!(
                model(&palette).status(false),
                Some(format!("[account] no account named \"{name}\"")),
                "a prefix is not a name: {typed}"
            );
            assert_eq!(press(&mut palette, "enter"), PaletteOutcome::Ignored);
            assert!(palette.is_open(), "the palette stays open on {typed}");
            assert!(palette.history().is_empty(), "nothing ran");
        }
    }

    #[test]
    fn with_no_records_to_read_every_name_is_refused() {
        let mut palette = with_records("accounts delete Home Loan");
        palette.set_records(None);

        assert_eq!(
            model(&palette).argument,
            Some("[account] no account named \"Home Loan\"".to_string())
        );
        assert_eq!(press(&mut palette, "enter"), PaletteOutcome::Ignored);
    }

    #[test]
    fn the_argument_preview_shows_the_resolved_record() {
        assert_eq!(
            model(&with_records("accounts delete HOME LOAN")).argument,
            Some("[account] Home Loan".to_string()),
            "the record's own name"
        );
        assert_eq!(
            model(&with_records("accounts delete")).argument,
            Some("[account] Home Loan".to_string()),
            "the preview Message before a name is typed"
        );
    }

    #[test]
    fn a_multi_word_name_before_another_argument_completes_quoted_and_the_quoted_value_resolves() {
        let mut palette = with_records("tags merge wo");
        press(&mut palette, "tab");
        assert_eq!(input(&palette), "tags merge \"Work trip\"");

        type_text(&mut palette, " tr");
        press(&mut palette, "tab");
        assert_eq!(
            input(&palette),
            "tags merge \"Work trip\" Travel",
            "the last Argument is not quoted"
        );
        assert_eq!(
            model(&palette).argument,
            Some("<tag> Work trip \u{b7} <into> Travel".to_string())
        );

        assert_eq!(
            press(&mut palette, "enter"),
            ran(
                "tags merge",
                vec![
                    ArgumentValue::Record(row(WORK_TRIP)),
                    ArgumentValue::Record(row(TRAVEL)),
                ]
            )
        );
    }

    #[test]
    fn a_quote_still_open_is_the_value_being_typed() {
        let mut palette = with_records("tags merge \"work t");
        press(&mut palette, "tab");
        assert_eq!(input(&palette), "tags merge \"Work trip\"");

        let mut palette = with_records("tags merge \"Work trip\" ");
        press(&mut palette, "tab");
        assert_eq!(
            input(&palette),
            "tags merge \"Work trip\" ",
            "nothing typed for the next Argument yet"
        );
    }

    /// A Client's Settings pages: a module's View and a This device page.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Page {
        Units,
        Logs,
    }

    fn page_group(page: Page) -> CommandGroup {
        match page {
            Page::Units => CommandGroup::Units,
            Page::Logs => CommandGroup::Settings,
        }
    }

    fn listed_binding(command: &'static str, name: &'static str) -> PageBinding {
        PageBinding {
            command,
            chord: String::new(),
            palette: Palette::Listed {
                name,
                description: plain,
                arguments: &[],
                aliases: &[],
            },
            not_yet_built: false,
        }
    }

    fn listed_name(listing: &Listing<PaletteEffect<Page, ClientCommand<Page>>>) -> &'static str {
        match listing.binding.palette {
            Palette::Listed { name, .. } => name,
            Palette::Hidden => "",
        }
    }

    #[test]
    fn a_page_lists_a_repeated_name_once_by_its_first_binding_and_no_hidden_one() {
        let hidden = PageBinding {
            palette: Palette::Hidden,
            ..listed_binding("move_down", "")
        };
        let bindings = [
            listed_binding("new", "units new"),
            hidden,
            listed_binding("tab_new", "units new"),
            listed_binding("edit", "units edit"),
        ];
        let listings = page_listings(ActiveView::Settings(Page::Units), &bindings, page_group);
        let listed: Vec<_> = listings
            .iter()
            .map(|listing| (listed_name(listing), listing.binding.command))
            .collect();
        assert_eq!(listed, [("units new", "new"), ("units edit", "edit")]);
    }

    #[test]
    fn a_listing_keeps_its_bindings_mark() {
        let bindings = [
            PageBinding {
                not_yet_built: true,
                ..listed_binding("clear", "logs clear")
            },
            listed_binding("copy", "logs copy"),
        ];
        let marks: Vec<_> = page_listings(ActiveView::Settings(Page::Logs), &bindings, page_group)
            .iter()
            .map(|listing| listing.binding.not_yet_built)
            .collect();
        assert_eq!(marks, [true, false]);
    }

    #[test]
    fn a_pages_listings_sit_under_its_views_group() {
        let bindings = [listed_binding("new", "x new")];
        let group = |page| page_listings(page, &bindings, page_group)[0].group;
        assert_eq!(
            group(ActiveView::Settings(Page::Units)),
            CommandGroup::Units
        );
        assert_eq!(
            group(ActiveView::Settings(Page::Logs)),
            CommandGroup::Settings
        );
        assert_eq!(group(ActiveView::Import), CommandGroup::Transactions);
        assert_eq!(
            group(ActiveView::Placeholder(Noun::BalanceChecks)),
            CommandGroup::BalanceChecks
        );
    }

    #[test]
    fn each_listing_runs_its_command_on_the_page_at_the_pages_destination() {
        let bindings = [listed_binding("new", "budgets new")];
        let effects: Vec<_> = [ActiveView::Budgets, ActiveView::Settings(Page::Units)]
            .into_iter()
            .map(|page| page_listings(page, &bindings, page_group)[0].effect)
            .collect();
        assert_eq!(
            effects,
            [
                PaletteEffect::Client {
                    destination: Some(Destination::Noun(Noun::Budgets)),
                    effect: ClientCommand::Module {
                        page: ActiveView::Budgets,
                        command: "new",
                    },
                },
                PaletteEffect::Client {
                    destination: Some(Destination::Settings(Page::Units)),
                    effect: ClientCommand::Module {
                        page: ActiveView::Settings(Page::Units),
                        command: "new",
                    },
                },
            ]
        );
    }

    #[test]
    fn a_commands_noun_is_its_jumps_or_its_module_pages() {
        type Effect = PaletteEffect<Page, ClientCommand<Page>>;
        let jump: Effect = PaletteEffect::Shell(ShellCommand::Jump(Noun::Bills));
        assert_eq!(jump.noun(), Some(Noun::Bills));
        let module = ClientCommand::<Page>::Module {
            page: ActiveView::Budgets,
            command: "new",
        }
        .palette_effect();
        assert_eq!(module.noun(), Some(Noun::Budgets));
        let settings = ClientCommand::Module {
            page: ActiveView::Settings(Page::Logs),
            command: "clear",
        }
        .palette_effect();
        assert_eq!(settings.noun(), None);
        assert_eq!(
            ClientCommand::OpenSettingsPage(Page::Units)
                .palette_effect()
                .noun(),
            None
        );
        let help: Effect = PaletteEffect::Shell(ShellCommand::Help);
        assert_eq!(help.noun(), None);
    }

    /// The visible row of the listed Command `name`, its entry's row.
    fn visible_row_of(palette: &TestPalette, name: &str) -> usize {
        model(palette)
            .visible_rows()
            .iter()
            .position(|row| matches!(row, PaletteRow::Entry(entry) if entry.name == name))
            .unwrap_or_else(|| panic!("{name} is in view"))
    }

    /// The hovered match position the session holds, `None` while it rests on none.
    fn hovered(palette: &TestPalette) -> Option<usize> {
        palette.session.as_ref().and_then(|session| session.hovered)
    }

    /// The visible row that is a group header, the first one in view.
    fn visible_header(palette: &TestPalette) -> usize {
        model(palette)
            .visible_rows()
            .iter()
            .position(|row| matches!(row, PaletteRow::Header(_)))
            .expect("a header is in view")
    }

    #[test]
    fn hovering_a_row_shows_its_description_and_the_selection_stays_put() {
        let mut palette = opened();
        let first = selected(&palette).expect("a Command is selected");
        let before = model(&palette);
        let budgets = visible_row_of(&palette, "budgets");

        assert!(palette.hover(Some(budgets)));

        assert_eq!(selected(&palette), Some(first));
        assert_eq!(model(&palette).status(false), before.status(false));
        assert_eq!(
            model(&palette).description(),
            Some(row_named(&palette, "budgets").description.as_str())
        );
    }

    #[test]
    fn leaving_the_rows_gives_back_the_selected_rows_description() {
        let mut palette = opened();
        let first = selected(&palette).expect("a Command is selected");
        palette.hover(Some(visible_row_of(&palette, "budgets")));

        assert!(palette.hover(None));

        assert_eq!(
            model(&palette).description(),
            Some(row_named(&palette, first).description.as_str())
        );
        assert!(
            !palette.hover(None),
            "leaving the rows twice changes nothing"
        );
    }

    #[test]
    fn hovering_a_group_header_or_a_row_out_of_view_rests_on_none() {
        let mut palette = opened();
        let first = selected(&palette).expect("a Command is selected");

        assert!(!palette.hover(Some(visible_header(&palette))));
        assert!(!palette.hover(Some(999)));
        assert_eq!(
            model(&palette).description(),
            Some(row_named(&palette, first).description.as_str())
        );
    }

    #[test]
    fn a_key_a_text_edit_and_a_step_each_clear_the_hover() {
        let mut palette = opened();
        let budgets = visible_row_of(&palette, "budgets");

        palette.hover(Some(budgets));
        press(&mut palette, "down");
        assert_eq!(hovered(&palette), None, "a key clears the hover");

        palette.hover(Some(budgets));
        type_text(&mut palette, "b");
        assert_eq!(hovered(&palette), None, "a text edit clears the hover");

        palette.hover(Some(visible_row_of(&palette, "budgets")));
        palette.scroll(1.0);
        assert_eq!(hovered(&palette), None, "a step clears the hover");
    }

    /// The listed rows flagged as hovered, by name.
    fn hovered_rows(palette: &TestPalette) -> Vec<&'static str> {
        model(palette)
            .rows
            .into_iter()
            .filter_map(|row| match row {
                PaletteRow::Entry(entry) if entry.hovered => Some(entry.name),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn only_the_hovered_entry_row_is_flagged_and_a_key_or_a_step_unflags_it() {
        let mut palette = opened();
        assert!(hovered_rows(&palette).is_empty(), "nothing hovered at rest");

        palette.hover(Some(visible_row_of(&palette, "budgets")));
        assert_eq!(hovered_rows(&palette), vec!["budgets"]);

        palette.hover(Some(visible_header(&palette)));
        assert!(
            hovered_rows(&palette).is_empty(),
            "a header rests on no row"
        );

        palette.hover(Some(visible_row_of(&palette, "budgets")));
        press(&mut palette, "down");
        assert!(hovered_rows(&palette).is_empty(), "a key clears the flag");

        palette.hover(Some(visible_row_of(&palette, "budgets")));
        type_text(&mut palette, "b");
        assert!(
            hovered_rows(&palette).is_empty(),
            "a text edit clears the flag"
        );

        palette.hover(Some(visible_row_of(&palette, "budgets")));
        palette.scroll(1.0);
        assert!(hovered_rows(&palette).is_empty(), "a step clears the flag");
    }

    #[test]
    fn the_wheel_at_the_end_of_the_list_is_ignored_and_keeps_the_hover() {
        let mut palette = opened();
        palette.scroll(1000.0);
        let last = selected(&palette);
        palette.hover(Some(visible_row_of(&palette, "budgets")));
        let hover = hovered(&palette);
        assert!(hover.is_some());

        assert_eq!(palette.scroll(1.0), PaletteOutcome::Ignored);

        assert_eq!(selected(&palette), last);
        assert_eq!(hovered(&palette), hover, "an ignored wheel keeps the hover");
    }

    #[test]
    fn selecting_a_row_moves_the_selection_as_stepping_onto_it_does() {
        let mut stepped = opened();
        let mut clicked = opened();
        let budgets = visible_row_of(&clicked, "budgets");
        while selected(&stepped) != Some("budgets") {
            stepped.scroll(1.0);
        }

        assert_eq!(clicked.select_row(budgets), PaletteOutcome::Changed);

        assert_eq!(selected(&clicked), Some("budgets"));
        assert_eq!(model(&clicked).status(false), model(&stepped).status(false));
    }

    #[test]
    fn selecting_an_unavailable_row_shows_its_reason_on_the_status_line() {
        let mut palette = listing_under(&listings(), false);
        palette.open();

        assert_eq!(
            palette.select_row(visible_row_of(&palette, "close")),
            PaletteOutcome::Changed
        );

        assert_eq!(selected(&palette), Some("close"));
        assert_eq!(
            model(&palette).status(false),
            Some(msg::palette_unavailable(
                &Unavailable::NoOpenLedger.reason()
            ))
        );
    }

    #[test]
    fn selecting_a_group_header_or_an_out_of_range_row_changes_nothing() {
        let mut palette = opened();
        let before = model(&palette);

        assert_eq!(
            palette.select_row(visible_header(&palette)),
            PaletteOutcome::Ignored
        );
        assert_eq!(palette.select_row(999), PaletteOutcome::Ignored);

        assert_eq!(model(&palette), before);
    }

    #[test]
    fn a_wheel_row_moves_the_selection_as_the_dialog_steps_do() {
        let mut by_key = opened();
        let mut by_step = opened();

        press(&mut by_key, "down");
        by_step.scroll(1.0);
        assert_eq!(selected(&by_step), selected(&by_key));
        assert_ne!(selected(&by_step), selected(&opened()));

        press(&mut by_key, "up");
        by_step.scroll(-1.0);
        assert_eq!(selected(&by_step), selected(&by_key));
        assert_eq!(selected(&by_step), selected(&opened()));
    }

    /// A palette over `twelve_rows` four rows high, b4 selected so the window is b1 to b4 with
    /// Budgets' header just above it.
    fn b1_first_in_view() -> TestPalette {
        let mut palette = windowed(4);
        press(&mut palette, "down down down down down down down down");
        assert_eq!(selected(&palette), Some("b4"));
        assert_eq!(every_row(&palette).window, 7..11, "b1 to b4 in view");
        palette
    }

    #[test]
    fn clicking_the_row_under_a_header_out_of_view_keeps_its_hover_as_the_header_scrolls_in() {
        let mut palette = b1_first_in_view();
        palette.hover(Some(0));
        assert_eq!(hovered_rows(&palette), vec!["b1"]);

        assert_eq!(palette.select_row(0), PaletteOutcome::Changed);

        assert_eq!(every_row(&palette).window, 6..10, "its header scrolls in");
        assert_eq!(selected(&palette), Some("b1"));
        assert_eq!(
            hovered_rows(&palette),
            vec!["b1"],
            "the hover stays on the Command under the pointer"
        );
    }

    #[test]
    fn every_row_built_flags_the_same_hovered_command_as_the_window() {
        let mut palette = b1_first_in_view();
        palette.hover(Some(1));

        let flagged: Vec<_> = every_row(&palette)
            .rows
            .into_iter()
            .filter_map(|row| match row {
                PaletteRow::Entry(entry) if entry.hovered => Some(entry.name),
                _ => None,
            })
            .collect();

        assert_eq!(flagged, vec!["b2"]);
        assert_eq!(hovered_rows(&palette), flagged);
    }

    #[test]
    fn new_listings_or_a_new_capacity_clear_the_hover() {
        let mut palette = b1_first_in_view();
        palette.hover(Some(0));
        palette.set_listings(&twelve_rows(), true);
        assert_eq!(hovered(&palette), None, "new listings clear the hover");

        let mut palette = b1_first_in_view();
        palette.hover(Some(0));
        palette.set_capacity(4);
        assert_eq!(
            hovered(&palette),
            Some(5),
            "the same capacity changes nothing"
        );
        palette.set_capacity(6);
        assert_eq!(hovered(&palette), None, "a new capacity clears the hover");
    }

    #[test]
    fn the_wheel_steps_a_row_per_whole_row_and_carries_the_rest_within_one_opening() {
        let mut palette = opened();
        let first = selected(&palette);

        assert_eq!(palette.scroll(0.5), PaletteOutcome::Ignored, "half a row");
        assert_eq!(
            palette.scroll(0.5),
            PaletteOutcome::Changed,
            "adds up to one"
        );
        let second = selected(&palette);
        assert_ne!(second, first);

        palette.scroll(0.9);
        assert_eq!(
            palette.scroll(-0.5),
            PaletteOutcome::Ignored,
            "a turn the other way drops what was carried"
        );
        assert_eq!(selected(&palette), second);

        palette.scroll(-0.9);
        palette.close();
        palette.open();
        assert_eq!(
            palette.scroll(-0.5),
            PaletteOutcome::Ignored,
            "nothing carries into a fresh opening"
        );
    }

    #[test]
    fn the_hover_and_the_selection_hold_on_a_closed_palette() {
        let mut palette = palette();

        assert!(!palette.hover(Some(1)));
        assert_eq!(palette.select_row(1), PaletteOutcome::Ignored);
        assert_eq!(palette.scroll(1.0), PaletteOutcome::Ignored);
    }
}
