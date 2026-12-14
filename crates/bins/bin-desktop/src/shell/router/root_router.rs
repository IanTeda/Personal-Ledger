//! The root Router: what `lib-shell`'s Presenter asks of the Desktop, and the one place one module
//! is called from another (#820). [`Root::with_router`] lends it every field of `Root` but the
//! Presenter for one call, so the Presenter acts on its own state and calls the Router for what
//! reaches a View or the frame, inside the input it is handling ([`Root::send_with_router`]): one
//! commit covers whatever the key ran. A module call it reaches joins that input, through the
//! page's `handle` or `join_or_send`, never a `send` of its own (#929). An `impl Root` block of the
//! root Router, which is `Root` itself, and the Router struct it lends.

use lib_core::configuration::KeyBindingConfig;
use std::path::Path;
use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, ScrollHandle};
use lib_core::Clock;
use lib_database::{Storage, WriteFailure};
use lib_ledger_creation::presenter::SharedLedgerCreation;
use lib_shell::{
    Arrival, ClientCommand, HelpGroup, LedgerFolders, Movement, PaletteRun, ShellDialog,
    ShellInput, ShellKey, ShellRouter,
};
use lib_toast::{Notice, Notify, ToastKind};
use lib_viper::keymap::ArgumentValue;

use super::{LedgerFile, OpenLedger, Root, ShellPresenter, explorer::file_name};
use crate::documents::{DocumentsMode, LibraryScope, LibrarySort};
use crate::navigation::active_view::ActiveView;
use crate::navigation::command::colour_choice;
use crate::navigation::nav::Noun;
use crate::persistence::StateFile;
use crate::settings::state::SettingsView;
use crate::shell::state::ShellState;
use crate::shell::view::dialog_entity::{DialogHandle, ModuleDialog};
use crate::shell::view::module_page::PageCue;
use crate::shell::view::page_handle::PageHandle;
use crate::shell::view::rail as rail_view;
use crate::shell::view::window_size::WindowSize;
use crate::view::active;
use lib_core::configuration::ConfigKey;
use lib_settings::DisplayOutput;

use crate::reversal::Reversal;
use lib_shell::Step;

/// The Documents mode, Library scope and sort a Ledger's Documents page opens on.
type DocumentsState = (DocumentsMode, LibraryScope, LibrarySort);

/// Every part of `Root` but the Shell's Presenter, borrowed for one call of it.
pub(super) struct RootRouter<'a, 'b> {
    /// The Open Ledger, `None` with no Ledger open; `:open`, `:new` and `:close` replace it.
    pub(super) open: &'a mut Option<OpenLedger>,
    settings: &'a Entity<SettingsView>,
    state: &'a mut ShellState,
    view_x_scroll_handle: &'a ScrollHandle,
    documents_state: &'a mut Option<DocumentsState>,
    /// The state file, whose last Ledger `:open`, `:new` and `:close` change.
    state_file: &'a mut StateFile,
    /// Set when a Ledger is installed or closed, so `with_router` rebuilds the palette's Commands
    /// once after the input rather than after every one.
    ledger_swapped: &'a mut bool,
    keybindings: &'a KeyBindingConfig,
    /// The device's Price Sources, which a Ledger opened now fetches its Units' prices from.
    price_sources: &'a lib_prices::SharedPriceSources,
    /// The creation port the Create ledger Dialog writes through, and the folder reads the file
    /// explorer makes, both handed in at the composition root.
    creation: &'a SharedLedgerCreation,
    folders: &'a Rc<dyn LedgerFolders>,
    /// The Shell's Clock, which a Ledger opened now is built on.
    clock: Clock,
    /// The Window Size the window is drawn at, which the rail toggle flips the rail for.
    window_size: WindowSize,
    pub(super) cx: &'a mut Context<'b, Root>,
}

impl Notify for RootRouter<'_, '_> {
    /// Queues `notice`, for the input's `send` to drain into the Shell.
    fn notify(&mut self, notice: Notice) {
        crate::notices::Queue.notify(notice);
    }
}

impl ShellRouter for RootRouter<'_, '_> {
    type Failure = WriteFailure;
    type Effect = ClientCommand<crate::settings::SettingsPage>;
    type Reversal = Reversal;
    type SettingsPlace = crate::settings::SettingsPlace;

    /// The Settings frame's place, which it owns: the history reads it live (#1954).
    fn settings_place(&self) -> crate::settings::SettingsPlace {
        self.settings.read(self.cx).place()
    }

    /// Generates the new month's Bill Schedule, committed as the day poll's one write. The Dashboard
    /// keeps its view model by the day, so it rebuilds on its own. The Budgets page moves a month on
    /// its old one on to the new, and the Documents page bands its Key Dates against the new day and
    /// drops a Financial Year scope that has left the rail. The Bills page catches up on its own next
    /// event too, which finds nothing left to generate. With no Ledger open there is nothing to move.
    fn month_turned(&mut self, today: lib_core::Date) {
        let Some(open) = self.open.as_ref() else {
            return;
        };
        crate::bills::new_month(&open.ports.bills(), today);
        open.views.budgets.update(self.cx, |budgets, cx| {
            budgets.send(lib_budgets::presenter::BudgetsPageEvent::MonthTurned, cx);
        });
        open.views.documents.update(self.cx, |documents, cx| {
            documents.send(
                lib_documents::presenter::DocumentsPageEvent::MonthTurned,
                cx,
            );
        });
    }

    /// Puts each domain `failure` names back as stored, with an Error Toast for each. A failure
    /// arriving with no Ledger open has nothing left to put back.
    fn write_failed(&mut self, failure: WriteFailure) {
        let Some(open) = self.open.as_ref() else {
            return;
        };
        for notice in super::write_failures::roll_back(&failure, open, self.cx).0 {
            self.notify(notice);
        }
    }

    /// Steps the Ledger's rows through the ports, then each Configuration key to its raw value on
    /// that side of the change ([`ConfigReversal::writes`]): Undo puts both back as they were
    /// before it, Redo writes them again as it left them.
    ///
    /// [`ConfigReversal::writes`]: crate::reversal::ConfigReversal::writes
    fn step(&mut self, reversal: &Reversal, step: Step) -> lib_shell::Result<()> {
        let stepped = match &reversal.ledger {
            Some(ledger) => self.step_ledger(|ports| ports.step(ledger, step)),
            None => Ok(()),
        };
        stepped
            .and_then(|()| self.restore(&reversal.configuration.writes(step)))
            .map_err(shell_error)
    }

    /// The handoff: "`g` + an unbound key is a no-op: clear the pending prefix and flash the hint
    /// strip."
    fn not_a_jump(&mut self, sequence: String) {
        self.notify(Notice::Status(crate::msg::desktop_status_not_a_jump(
            &sequence,
        )));
    }

    fn ledger_open(&self) -> bool {
        self.open.is_some()
    }

    fn refused_without_ledger(&mut self) {
        self.notify(Notice::Status(
            crate::msg::desktop_status_refused_no_ledger(":open", ":new"),
        ));
    }

    /// Drops a settled collapsed-rail tooltip, meaningless once the rail that anchors it changes
    /// shape.
    fn toggle_rail(&mut self) -> (WindowSize, bool) {
        self.state.collapsed_rail_tooltip = None;
        let start_hidden = self.state.start_sidebar_minimised;
        (self.window_size, start_hidden)
    }

    /// The TopBar's close button's `Quit`, so `on_app_quit` saves the last Ledger, View and
    /// Settings page and waits for pending writes as it does there. Dispatched once this input's
    /// update ends, since the window is leased to it until then.
    fn quit(&mut self) {
        self.cx.defer(|cx| cx.dispatch_action(&crate::shell::Quit));
    }

    /// Through Settings › General's Toasts row, which writes the Preference and hands it back to
    /// the Shell's Toasts.
    fn set_toasts(&mut self, on: bool) {
        self.settings
            .update(self.cx, |view, cx| view.set_toasts(on, cx));
    }

    fn view_back(&mut self, noun: Noun) -> bool {
        active_page(noun, self.settings, self.open.as_ref(), self.cx)
            .is_some_and(|page| page.escape(self.cx))
    }

    /// The Settings frame's own: it scrolls the body or steps its index. Every other View binds
    /// the movements it takes in its keymap, and a placeholder, or the no Ledger open content, has
    /// nothing to move through.
    fn move_selection(&mut self, noun: Noun, movement: Movement) {
        if let ActiveView::Settings(_) =
            active_view(noun, self.settings, self.open.as_ref(), self.cx)
        {
            self.settings
                .update(self.cx, |view, cx| view.apply_movement(movement, cx));
        }
    }

    fn context_rail_count(&self, noun: Noun) -> usize {
        rail_view::context::entity_count(noun)
    }

    fn arrive(&mut self, arrival: Arrival<crate::settings::SettingsPlace>) {
        let noun = match arrival {
            Arrival::Entered(noun) | Arrival::Reentered(noun) | Arrival::Opening(noun) => noun,
            Arrival::Returned(_) => Noun::Settings,
        };
        let view = active_view(noun, self.settings, self.open.as_ref(), self.cx);
        arrive(
            self.view_x_scroll_handle,
            view,
            arrival,
            self.settings,
            self.open.as_ref(),
            self.cx,
        );
    }

    fn help_group(&mut self, noun: Noun) -> Option<HelpGroup> {
        active_page(noun, self.settings, self.open.as_ref(), self.cx)
            .and_then(|page| page.help_group(self.cx))
    }

    fn host_dialog(&mut self, dialog: ShellDialog) {
        let handle = match dialog {
            ShellDialog::Help(presenter) => {
                DialogHandle::new(self.cx.new(|_| ModuleDialog::new(presenter, |(), _| {})))
            }
            ShellDialog::ToastHistory(presenter) => {
                DialogHandle::new(self.cx.new(|_| ModuleDialog::new(presenter, |(), _| {})))
            }
            ShellDialog::NotYetBuilt(presenter) => {
                DialogHandle::new(self.cx.new(|_| ModuleDialog::new(presenter, |(), _| {})))
            }
        };
        super::dialogs::host(self.state, handle, self.cx);
    }

    /// Flushes the Open Ledger's writes and drops everything built on it. A write that failed
    /// since the last poll raises one Error Toast, since there is nothing left to put back. The
    /// remembered last Ledger is cleared, so the next run starts with none.
    fn close_ledger(&mut self) {
        let Some(open) = self.open.take() else {
            return;
        };
        *self.ledger_swapped = true;
        *self.documents_state = Some(open.views.documents.read(self.cx).presenter().persisted());
        self.report_failures_on_close(&open);
        crate::input::close_ledger(self.cx);
        // Dropped here, once the failures are read: the writer flushes again, which finds nothing.
        drop(open);
        self.settings
            .update(self.cx, |view, cx| view.close_ledger(cx));
        self.settings.update(self.cx, |view, cx| {
            view.assistants_ledger(lib_assistant::presenter::LedgerState::Closed, None, cx);
            view.price_sources_ledger(None, cx);
        });
        self.state_file.ledger_closed();
        self.show_last_ledger();
    }

    /// Runs `run`'s effect on its destination, which the Shell has shown: one exhaustive match over
    /// `lib-shell`'s [`ClientCommand`], the one source of truth for what a Command does. The Shell
    /// runs its own effects (`PaletteEffect::Shell`), so they never reach here.
    fn run_effect(&mut self, run: PaletteRun<ClientCommand<crate::settings::SettingsPage>>) {
        match run.effect {
            ClientCommand::OpenSettingsPage(section) => {
                self.open_settings_page(section, run.arrived);
            }
            // The Shell has shown the Colour Commands' page, Settings › Display; a value typed is
            // then set.
            ClientCommand::Colour { page, command } => {
                self.open_settings_page(page, run.arrived);
                if let Some(colour) = colour_choice(command, &run.arguments) {
                    self.settings
                        .update(self.cx, |view, cx| view.choose_colour(colour, cx));
                }
            }
            ClientCommand::Module { page, command } => {
                if !self.run_module_command(page, command, &run.arguments, run.arrived) {
                    self.notify(Notice::Status(crate::msg::desktop_status_command_refused(
                        run.name,
                    )));
                }
            }
        }
    }

    fn folders(&self) -> &dyn LedgerFolders {
        &**self.folders
    }

    /// Opens the Ledger file at `path` in place of the Open Ledger, if any, saying so. The Open
    /// Ledger's writes land first, so reopening its own file reads them back; it is swapped out
    /// only once the new file has opened, so a file that won't open leaves it as it was, or none
    /// open, and an Error Toast says why. Never creates a file.
    fn open_ledger(&mut self, path: &Path) -> bool {
        self.flush();
        match crate::open_ledger_file(path, self.clock.today()) {
            Ok(storage) => {
                self.swap_in_ledger(path, storage);
                self.notify(Notice::Toast(
                    ToastKind::Success,
                    lib_locale::msg::toast_ledger_opened(&file_name(path)),
                ));
                true
            }
            Err(error) => {
                self.notify(ledger_open_failed(path, &error));
                false
            }
        }
    }

    /// Opens the Create ledger Dialog on `path`, which writes nothing until Create. Returns
    /// `false` either way: the explorer stays up under the Dialog, for another pick if Esc
    /// cancels it, and [`Root::ledger_created`] finishes the job once Create has written the file.
    fn create_ledger(&mut self, path: &Path) -> bool {
        let root = self.cx.weak_entity();
        let dialog = crate::ledger_creation::open(
            path.to_path_buf(),
            self.creation.clone(),
            self.clock.today(),
            move |created, cx| {
                // The Dialog is mid-input, inside the Shell's own update: the Shell opens the new
                // Ledger once that update ends.
                let root = root.clone();
                cx.defer(move |cx| {
                    // A Shell gone with its window has no Ledger to open.
                    let _ = root.update(cx, |root, cx| root.ledger_created(&created.path, cx));
                });
            },
            self.cx,
        );
        super::dialogs::host(self.state, DialogHandle::new(dialog), self.cx);
        false
    }

    /// Settings › General's Presenter writes it and says how that went (DESKTOP-188), in effect
    /// only once applied; nothing moves, and the Open Ledger stays open.
    fn set_data_folder(&mut self, folder: &Path) -> bool {
        self.settings
            .update(self.cx, |view, cx| view.set_data_folder(folder, cx))
            .in_effect()
    }
}

impl RootRouter<'_, '_> {
    /// Opens Settings page `section` for a Command, as an arrival when the Shell `arrived` on
    /// Settings from another View for it ([`PaletteRun::arrived`]), else as a move. Whether the
    /// page showed.
    fn open_settings_page(
        &mut self,
        section: crate::settings::SettingsPage,
        arrived: bool,
    ) -> bool {
        self.settings.update(self.cx, |view, cx| {
            if arrived {
                view.arrive(section, cx)
            } else {
                view.open_page(section, cx)
            }
        })
    }

    /// Writes an entry's Ledger rows through `step` as the Undo or Redo input's writes, then commits them
    /// at once and waits for the writer, so a failed step is known before History moves the entry
    /// (#1247): the failure is rolled back as any failed write is, with an Error Toast naming the
    /// domain, and the step returns [`lib_shell::Error::LedgerNotSaved`] for the Shell to word. A failure from an earlier input still waiting to be read is
    /// rolled back first, so it isn't taken for this step's. With no Ledger open there is nothing
    /// to step, which can't happen: a closed Ledger's parts leave History.
    fn step_ledger(&mut self, step: impl FnOnce(&lib_database::LedgerPorts)) -> crate::Result<()> {
        let Some(open) = self.open.as_ref() else {
            return Err(lib_shell::Error::LedgerNotSaved { reloaded: false }.into());
        };
        for failure in open.flush_and_take_failures() {
            self.write_failed(failure);
        }
        let Some(open) = self.open.as_ref() else {
            return Err(lib_shell::Error::LedgerNotSaved { reloaded: false }.into());
        };
        step(&open.ports);
        crate::input::commit_now(self.cx);
        let failures = open.flush_and_take_failures();
        let failed = !failures.is_empty();
        let mut reloaded = true;
        let mut notices = Vec::new();
        for failure in failures {
            tracing::error!(
                error = %failure.error,
                domains = ?failure.domains,
                "Failed to save an Undo or Redo"
            );
            let (rolled_back, read_back) =
                super::write_failures::roll_back(&failure, open, self.cx);
            reloaded &= read_back;
            notices.extend(rolled_back);
        }
        for notice in notices {
            self.notify(notice);
        }
        if failed {
            Err(lib_shell::Error::LedgerNotSaved { reloaded }.into())
        } else {
            Ok(())
        }
    }

    /// Puts `changes` back in the configuration file through Settings, whose pages repaint from what
    /// the file then reads and route what takes effect at once as a write does. The first that
    /// didn't go back is returned.
    fn restore(&mut self, changes: &[(ConfigKey, Option<String>)]) -> crate::Result<()> {
        self.settings
            .update(self.cx, |view, cx| view.restore_device(changes, cx))
    }

    /// Opens the Ledger file the Create ledger Dialog has just written, in place of the Open
    /// Ledger, if any, as [`ShellRouter::open_ledger`] does, but saying it was created. The Open
    /// Ledger's writes land first. Whether it opened; one that didn't says why and is removed, so
    /// the failed create leaves no file.
    pub(super) fn open_created(&mut self, path: &Path) -> bool {
        self.flush();
        match crate::open_created_ledger_file(path, self.clock.today()) {
            Ok(storage) => {
                self.swap_in_ledger(path, storage);
                self.notify(Notice::Toast(
                    ToastKind::Success,
                    lib_locale::msg::toast_ledger_created(&file_name(path)),
                ));
                true
            }
            Err(error) => {
                self.notify(ledger_open_failed(path, &error));
                false
            }
        }
    }

    /// The Display output, which Settings › Display's Presenter holds.
    fn display_output(&self) -> DisplayOutput {
        self.settings.read(self.cx).display_output(self.cx)
    }

    /// Waits for the Open Ledger's writes to land in its file, before another file is opened in
    /// its place.
    fn flush(&self) {
        if let Some(open) = self.open.as_ref() {
            open.flush();
        }
    }

    /// Makes the Ledger file at `path`, open on `storage`, the Open Ledger, remembering it for the
    /// next start. The Shell lands on its Dashboard.
    fn swap_in_ledger(&mut self, path: &Path, storage: Storage) {
        self.install_ledger(LedgerFile::opened(path.to_path_buf(), storage));
    }

    /// Opens `ledger` as the Open Ledger, building everything on it under the `[keybindings]` in
    /// effect, in place of any Ledger open before, which is dropped once the new one is built. A
    /// Ledger with a file is the one On start reopens, written into the state file if it changed,
    /// so a crash or a kill still reopens it (#1928): every way a Ledger opens comes through here.
    pub(super) fn install_ledger(&mut self, ledger: LedgerFile) {
        let opened = OpenLedger::build(
            ledger,
            self.keybindings,
            self.price_sources,
            &self.clock,
            self.settings,
            self.cx,
        );
        if let Some(open) = self.open.as_ref() {
            *self.documents_state =
                Some(open.views.documents.read(self.cx).presenter().persisted());
        }
        if let Some(replaced) = self.open.replace(opened) {
            // Reported before it drops, as `:close` does, so a write it lost is never silent.
            self.report_failures_on_close(&replaced);
        }
        if let Some((mode, scope, sort)) = *self.documents_state
            && let Some(open) = self.open.as_ref()
        {
            open.views.documents.update(self.cx, |page, cx| {
                page.send(
                    lib_documents::presenter::DocumentsPageEvent::Restore { mode, scope, sort },
                    cx,
                );
            });
        }
        *self.ledger_swapped = true;
        // The Views that read their keys and Display Preferences after construction take
        // `[keybindings]` and the Preferences here, so the Open Ledger comes up under them whoever
        // opens it.
        set_view_keymaps(self.settings, self.open.as_ref(), self.keybindings, self.cx);
        let display = self.display_output();
        push_display_preferences(self.settings, self.open.as_ref(), display, self.cx);
        let path = self
            .open
            .as_ref()
            .and_then(OpenLedger::path)
            .map(Path::to_path_buf);
        if let Some(path) = &path {
            self.state_file.ledger_opened(path);
        }
        self.show_last_ledger();
        let price_sources = self
            .open
            .as_ref()
            .map(super::device_price_tests::page_ledger);
        self.settings.update(self.cx, |view, cx| {
            view.assistants_ledger(lib_assistant::presenter::LedgerState::Open, path, cx);
            view.price_sources_ledger(price_sources, cx);
        });
    }

    /// Flushes the closing Ledger `open` and reports a write that failed since the last poll: each
    /// is logged, and one Error Toast names the file, since there is nothing left to put back.
    fn report_failures_on_close(&mut self, open: &OpenLedger) {
        let failures = open.flush_and_take_failures();
        for failure in &failures {
            tracing::error!(
                error = %failure.error,
                domains = ?failure.domains,
                "A write failed as the Ledger closed"
            );
        }
        tracing::info!(path = ?open.path(), "Closed the Ledger file");
        if !failures.is_empty() {
            let name = open.path().map(file_name).unwrap_or_default();
            self.notify(Notice::Toast(
                ToastKind::Error,
                crate::msg::desktop_toast_write_failed_on_close(&name),
            ));
        }
    }

    /// Shows the Last Ledger on the General page.
    pub(super) fn show_last_ledger(&mut self) {
        let last_ledger = self.state_file.last_ledger().map(Path::to_path_buf);
        self.settings.update(self.cx, |view, cx| {
            view.set_last_ledger(last_ledger, cx);
        });
    }

    /// A module Command on its page, which the Shell has shown (Settings' page, opened here with
    /// focus in it): the page's Router takes the event its keymap binds `command` to, inside the
    /// input, as the key's is, or the one it builds from `arguments` when the binding takes an
    /// Argument. Whether the page took it: a This Ledger page Settings refused to
    /// open with no Ledger open takes nothing. `arrived` as [`Self::open_settings_page`] takes it.
    fn run_module_command(
        &mut self,
        page: ActiveView,
        command: &'static str,
        arguments: &[ArgumentValue],
        arrived: bool,
    ) -> bool {
        if let ActiveView::Settings(section) = page
            && !self.open_settings_page(section, arrived)
        {
            return false;
        }
        let cx = &mut *self.cx;
        let views = self.open.as_ref().map(|open| &open.views);
        active::page(page, views, self.settings)
            .is_some_and(|handle| handle.module_command(command, arguments, cx))
    }
}

/// The View showing `noun`: Settings' page, or the Transactions destination's Import step while
/// it is open.
fn active_view(
    noun: Noun,
    settings: &Entity<SettingsView>,
    open: Option<&OpenLedger>,
    cx: &App,
) -> ActiveView {
    ActiveView::derive(
        noun,
        settings.read(cx).selected_section(),
        open.is_some_and(|open| open.views.import.read(cx).presenter().is_open()),
    )
}

/// The View showing `noun` through the one hosting trait, `None` for a View `Root` still draws (a
/// placeholder, or with no Ledger open the no Ledger open content).
fn active_page<'a>(
    noun: Noun,
    settings: &'a Entity<SettingsView>,
    open: Option<&'a OpenLedger>,
    cx: &App,
) -> Option<&'a dyn PageHandle> {
    active::page(
        active_view(noun, settings, open, cx),
        open.map(|open| &open.views),
        settings,
    )
}

/// The person arrived on `view` as `arrival` says (#1955). A new noun's view is a different
/// (usually much shorter) length -- carrying over the old scroll offset could leave it scrolled past
/// all its content, rendering blank -- so every arrival starts scrolled to the top. The View is then
/// cued: told it is entered (`PageCue::Entered`), so it can reset its own scroll and focus, for an
/// arrival on another noun or one that opens what it shows, which Settings resumes nothing for;
/// entered then re-entered (`PageCue::Reentered`) for a jump onto the noun showing, which sends
/// Settings home to its index; and for a Back or Forward onto a place in Settings, the frame
/// restores it. The Import step is the Transactions destination's second View: entering it closes
/// the step, so the list it uncovers is told too.
pub(super) fn arrive(
    view_x_scroll_handle: &ScrollHandle,
    view: ActiveView,
    arrival: Arrival<crate::settings::SettingsPlace>,
    settings: &Entity<SettingsView>,
    open: Option<&OpenLedger>,
    cx: &mut App,
) {
    view_x_scroll_handle.set_offset(gpui::Point::default());
    // Leaving Settings for another View saves what its open page has open, as one input (or in
    // the one that navigated).
    if !matches!(view, ActiveView::Settings(_)) && settings.read(cx).page_has_open(cx) {
        crate::input::join_or_send(cx, |cx| {
            settings.update(cx, |settings, cx| settings.left(cx));
        });
    }
    if let Arrival::Returned(place) = arrival {
        settings.update(cx, |view, cx| view.restore(place, cx));
        return;
    }
    let opening_settings =
        matches!(arrival, Arrival::Opening(_)) && matches!(view, ActiveView::Settings(_));
    let views = open.map(|open| &open.views);
    let page = active::page(view, views, settings);
    if let Some(page) = page
        && !opening_settings
    {
        page.cue(PageCue::Entered, cx);
    }
    if let (ActiveView::Import, Some(views)) = (view, views) {
        views.transactions.cue(PageCue::Entered, cx);
    }
    if let (Arrival::Reentered(_), Some(page)) = (arrival, page) {
        page.cue(PageCue::Reentered, cx);
    }
}

/// Settings and, with a Ledger open, its Views: every page `Root` hosts, for what each hears alike.
fn hosted_pages<'a>(
    settings: &'a Entity<SettingsView>,
    open: Option<&'a OpenLedger>,
) -> impl Iterator<Item = &'a dyn PageHandle> {
    let views = open.into_iter().flat_map(|open| open.views.all());
    std::iter::once(settings as &dyn PageHandle).chain(views)
}

/// The keys of Settings and the Open Ledger's Views, under `config`'s overrides: one input, so the
/// rebind costs one commit however many pages hear it.
pub(super) fn set_view_keymaps(
    settings: &Entity<SettingsView>,
    open: Option<&OpenLedger>,
    config: &KeyBindingConfig,
    cx: &mut App,
) {
    crate::input::join_or_send(cx, |cx| rebind_hosted_pages(settings, open, config, cx));
}

/// The keys of every hosted page and of the Dialogs the Open Ledger's Views open, under `config`'s
/// overrides.
fn rebind_hosted_pages(
    settings: &Entity<SettingsView>,
    open: Option<&OpenLedger>,
    config: &KeyBindingConfig,
    cx: &mut App,
) {
    if let Some(open) = open {
        open.dialog_keys.set(lib_viper::dialog::DialogKeys::of(
            &lib_shell::dialog_keymap(config),
        ));
    }
    for page in hosted_pages(settings, open) {
        page.rebind(config, cx);
    }
}

/// Hands the Display output to every hosted page, after a Settings change and as a Ledger opens.
/// One input, so one change costs one commit.
pub(super) fn push_display_preferences(
    settings: &Entity<SettingsView>,
    open: Option<&OpenLedger>,
    display: DisplayOutput,
    cx: &mut App,
) {
    crate::input::join_or_send(cx, |cx| display_hosted_pages(settings, open, display, cx));
}

/// Hands the Display output to every hosted page; the ones that draw with it keep it.
fn display_hosted_pages(
    settings: &Entity<SettingsView>,
    open: Option<&OpenLedger>,
    display: DisplayOutput,
    cx: &mut App,
) {
    for page in hosted_pages(settings, open) {
        page.display(display.page, cx);
    }
}

/// The Undo or Redo step's failure as `lib-shell` words it on the status line. Only
/// [`crate::Error::Shell`] reaches here, from [`RootRouter::step_ledger`] and
/// [`RootRouter::restore`]; any other variant is logged and said as the Ledger not saving.
fn shell_error(error: crate::Error) -> lib_shell::Error {
    match error {
        crate::Error::Shell(error) => error,
        other @ (crate::Error::Config(_)
        | crate::Error::Telemetry(_)
        | crate::Error::Database(_)
        | crate::Error::LedgerMissing
        | crate::Error::LedgerNotAFile
        | crate::Error::LedgerEmpty
        | crate::Error::LedgerUnreadable(_)
        | crate::Error::Io(_)
        | crate::Error::Json(_)) => {
            debug_assert!(
                false,
                "an Undo or Redo step failed outside lib-shell: {other:?}"
            );
            tracing::error!(error = ?other, "an Undo or Redo step failed with an error it never returns");
            lib_shell::Error::LedgerNotSaved { reloaded: false }
        }
    }
}

/// An Error Toast saying the Ledger file at `path` couldn't be opened, naming it and why, the why
/// picked by `error`'s variant (#977).
pub(super) fn ledger_open_failed(path: &Path, error: &crate::Error) -> Notice {
    Notice::Toast(
        ToastKind::Error,
        lib_locale::msg::toast_ledger_open_failed(
            &file_name(path),
            &crate::open_failure_reason(error),
        ),
    )
}

impl Root {
    /// Lends `act` the Shell's Presenter and the root Router over every other part of `Root`, the
    /// window drawn at `window_size`. A palette it opened starts at its top, and the file
    /// explorer's row list follows the folder it is on.
    pub(super) fn with_router<T>(
        &mut self,
        window_size: WindowSize,
        cx: &mut Context<'_, Self>,
        act: impl FnOnce(&mut ShellPresenter, &mut RootRouter<'_, '_>) -> T,
    ) -> T {
        let mut ledger_swapped = false;
        let Root {
            presenter,
            open,
            settings,
            state,
            view_x_scroll_handle,
            documents_state,
            state_file,
            keybindings,
            price_sources,
            creation,
            folders,
            ..
        } = self;
        let mut router = RootRouter {
            open,
            settings,
            state,
            view_x_scroll_handle,
            documents_state,
            state_file,
            ledger_swapped: &mut ledger_swapped,
            keybindings,
            price_sources,
            creation,
            folders,
            clock: presenter.clock().clone(),
            window_size,
            cx,
        };
        let acted = act(presenter, &mut router);
        // Which Commands are Unavailable turns on whether a Ledger is open, and a Ledger closed or
        // replaced takes its changes off History, since there is nothing left to undo them in.
        if ledger_swapped {
            self.presenter.ledger_closed(Reversal::drop_ledger);
            self.refresh_palette_entries();
        }
        self.keep_explorer_scroll();
        acted
    }

    /// [`Self::with_router`] as one input, committed once with its Notices drained.
    pub(super) fn send_with_router<T>(
        &mut self,
        window_size: WindowSize,
        cx: &mut Context<'_, Self>,
        act: impl FnOnce(&mut ShellPresenter, &mut RootRouter<'_, '_>) -> T,
    ) -> T {
        crate::input::send(cx, |cx| self.with_router(window_size, cx, act))
    }

    /// Delivers `input` to the Shell's Presenter as one input, with the root Router. Neither a
    /// tick nor a failure reads the Window Size.
    pub(super) fn send_shell(
        &mut self,
        input: ShellInput<WriteFailure>,
        cx: &mut Context<'_, Self>,
    ) {
        self.send_with_router(WindowSize::Large, cx, |presenter, router| {
            presenter.handle(input, router);
        });
    }

    /// Offers `chord` to the Shell's Presenter, which runs a command it keeps inside this one
    /// input, through the root Router. A key it passes on is no input of its own: nothing commits,
    /// and the next step that takes it is the input.
    pub(super) fn resolve_key(
        &mut self,
        chord: &str,
        window_size: WindowSize,
        cx: &mut Context<'_, Self>,
    ) -> ShellKey {
        crate::input::offer(cx, |cx| {
            let answer = self.with_router(window_size, cx, |presenter, router| {
                presenter.key(chord, router)
            });
            let taken = !matches!(answer, ShellKey::Passed { .. });
            (answer, taken)
        })
    }
}
