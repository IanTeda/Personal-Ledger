//! The Desktop's one door for input (#820): every module View click and key, every Dialog key and
//! button, the Shell's day poll and failed writes, and each Toast, status or write a View not yet
//! a module reports reach a Presenter through [`send`]. It runs the Presenter's `handle`, commits
//! exactly once, whether or not anything was written (an empty commit is a no-op in the writer),
//! reloads what the commit's deletes cascaded into, such as the Document Links to a deleted Payee,
//! announces in one `LedgerChanged` every domain the commit says the input wrote or cascaded into
//! and every domain a failed write's rollback reloaded (none, when there are none), then drains
//! the Notices the Routers queued into the Shell and redraws. No port or store commits for itself,
//! and nothing else calls the [`Announcer`] (#1081).
//!
//! A call from one module to another (the root Router's month turn, a Dialog handing its outcome
//! to its page) runs inside the current `send`, so the one commit covers every module's writes.
//! A nested `send` is a bug, refused by `debug_assert!`; a release build runs it inside the outer
//! one, so the one commit still holds.
//!
//! Every key takes one route, [`route_key`], offered to each step in turn until one takes it:
//!
//! 0. The focused text field, before its host reads the key: an open Dialog's, otherwise the open
//!    palette's input or the `:new` explorer's File name, otherwise the field a page's mode edits.
//!    It takes the clipboard commands, select all and the caret keys, sending each edit to its
//!    host; any other key goes on to the steps below.
//! 1. An open Dialog takes every key.
//! 2. A mode the active View entered for something of its own: its Search, a filter popover, an
//!    edit in place or Settings' page picker. The View reads the key through its `mode_key`, the
//!    page's `ModulePage::mode_key` or the Settings frame's (`esc` closes what it opened, then
//!    leaves the mode), and what it leaves is swallowed. The Shell's command palette and file
//!    explorer are modes too, but the Shell's: their `lib-shell` Presenters resolve their keys
//!    through the Dialog keymap. Who entered the current mode is recorded in `lib-shell`'s
//!    `NavState` (`view_owns_mode`), set by the View's `ViewEvent::EnterMode` and cleared on
//!    leaving any mode.
//! 3. `lib-shell`'s global keymap, which takes the keys the Shell keeps (`?`, `:`, `/`, the rail
//!    toggle, `shift+tab`, `esc`, the Toast keys and the `g` jumps) and passes the rest on.
//! 4. The focused module's keymap. In Settings that is the open page's, then the frame's
//!    (`lib-settings`). A key whose event the page hands on (the Colour Theme grid's `tab`, once it
//!    has left the grid) goes on to the Shell's fallback inside the page's input, so the key is
//!    still one input with one commit.
//! 5. The fall-back: a key no step took goes back to the Shell when its global keymap binds it to
//!    focus `tab`, `a`, a movement or `enter`, so a list's own `tab` or `a` wins over the Shell's.
//!    A movement the Shell falls back on in Settings is the frame's own: it scrolls the body or
//!    steps the index. Any other key goes nowhere: every View is a module, with no leftover key
//!    handler (#1100).
//!
//! Each step that reaches a Presenter does so through its own `send`.
//!
//! Before any step, the Shell's Presenter hears the key arrive and clears the status message, so a
//! message the key sets answers it alone. The Notices drain into the Presenter's Toast stack and
//! status line.
//!
//! The Shell's own commands act inside the key's one input too: the root Router acts on each global
//! command, a palette Command and the file the explorer chose from inside the `send` (or, for the
//! global keymap, the [`offer`]) the key arrived in, so a View or module it reaches joins that
//! input rather than sending its own (#1065).

use std::borrow::BorrowMut;
use std::collections::BTreeSet;
use std::rc::Rc;

use gpui::{App, Entity, Global, WeakEntity};
use lib_database::{Commit, Committed, Domain};
use lib_shell::ShellCommand;

use crate::announcer::Announcer;
use crate::shell::router::Root;

/// What [`send`] reaches through: the commit every store's writes end in, the Announcer it
/// announces what the commit changed through, and the Shell the Notices drain into. One per
/// window's App, installed by `shell::router::build`.
struct Door {
    /// The Open Ledger's commit and Announcer, installed by `OpenLedger::build`: here rather than
    /// on `Root` because `send` runs while `Root` may be mid-update. `None` with no Ledger open,
    /// when an input has nothing to commit or announce.
    ledger: Option<(Rc<dyn Commit>, Entity<Announcer>)>,
    shell: WeakEntity<Root>,
    /// Whether a `send` is running, so a second one inside it is caught.
    open: bool,
    /// The domains read back from the file during the running input (a failed write's rollback),
    /// announced with what it wrote.
    reloaded: BTreeSet<Domain>,
    /// What the running input committed early through [`commit_now`], reloaded and announced with
    /// its end commit.
    committed: Committed,
}

impl Global for Door {}

/// Opens the door, draining into `shell`, with no Ledger to commit to yet. Called once, by
/// `shell::router::build`.
pub(crate) fn install(shell: WeakEntity<Root>, cx: &mut App) {
    cx.set_global(Door {
        ledger: None,
        shell,
        open: false,
        reloaded: BTreeSet::new(),
        committed: Committed::default(),
    });
}

/// Ends every input from now on in `commit`, the Open Ledger's, announcing what it changed through
/// `announcer`. Called by `OpenLedger::build`; a door not yet installed (a unit test building a
/// part with no Shell) is left without one.
pub(crate) fn open_ledger(commit: Rc<dyn Commit>, announcer: Entity<Announcer>, cx: &mut App) {
    if cx.has_global::<Door>() {
        cx.global_mut::<Door>().ledger = Some((commit, announcer));
    }
}

/// Stops ending inputs in the closed Ledger's commit, so nothing commits to its dropped writer.
/// Called by `Root::close_ledger`; a door not yet installed is left as it is.
pub(crate) fn close_ledger(cx: &mut App) {
    if cx.has_global::<Door>() {
        cx.global_mut::<Door>().ledger = None;
    }
}

/// Notes that `domain` was read back from the file during the running input, so the input's one
/// announcement names it: a failed write's rollback changes memory without writing.
pub(crate) fn reloaded(domain: Domain, cx: &mut App) {
    if cx.has_global::<Door>() {
        cx.global_mut::<Door>().reloaded.insert(domain);
    }
}

/// Commits the running input's writes so far, before it ends: an Undo or Redo, which waits for the
/// writer to know whether its step held before History moves the entry (#1247). What it committed
/// is reloaded and announced with the input's end commit, which then has nothing left of it to
/// send. Outside an input, or with no Ledger open, there is nothing to commit.
pub(crate) fn commit_now(cx: &mut App) {
    if !sending(cx) {
        return;
    }
    let door = cx.global_mut::<Door>();
    if let Some((commit, _)) = &door.ledger {
        let committed = commit.commit();
        door.committed.merge(committed);
    }
}

/// Whether an input is being handled now, so a write made inside it waits for its commit rather
/// than asking for one of its own.
pub(crate) fn sending(cx: &App) -> bool {
    cx.try_global::<Door>().is_some_and(|door| door.open)
}

/// Hands `handle` to its Presenter as part of the input being sent, when one is, so it shares that
/// input's commit and nothing nests a `send`; else sends it as an input of its own. A module's
/// click or key that another module's input may already be sending (a Dialog's, the palette's,
/// a hand-off) goes through here rather than choosing between the two itself.
pub(crate) fn join_or_send<C: BorrowMut<App>, R>(
    cx: &mut C,
    handle: impl FnOnce(&mut C) -> R,
) -> R {
    let app: &App = cx.borrow();
    if sending(app) {
        handle(cx)
    } else {
        send(cx, handle)
    }
}

/// Delivers one input: runs `handle`, which hands it to its Presenter, then commits once, reloads
/// each domain the commit's deletes cascade into (ADR-0046's 2026-11-02 amendment), announces what
/// the input changed, reads the rail's badge counts again if it changed anything, closes what it
/// changed into one History entry, drains the queued Notices into the Shell and redraws it. The reload and drain wait for the current update to
/// end, since the Shell may be the Entity handling the input. Without a door (a unit test that
/// builds a part with no Shell), it only runs `handle`.
pub(crate) fn send<C: BorrowMut<App>, R>(cx: &mut C, handle: impl FnOnce(&mut C) -> R) -> R {
    offer(cx, |cx| (handle(cx), true))
}

/// Delivers an input that may decline, as [`send`] does: `handle` says whether it took the input.
/// One it took commits once and drains; one it declined commits nothing and drains nothing, so the
/// step of the key route that takes the key next is its one input. One it declined that still read
/// a domain back is delivered as taken, so the read is announced with this input, not the next.
/// The Shell's global keymap offers each key this way, passing on most keys without a Router call.
pub(crate) fn offer<C: BorrowMut<App>, R>(
    cx: &mut C,
    handle: impl FnOnce(&mut C) -> (R, bool),
) -> R {
    if !cx.borrow_mut().has_global::<Door>() {
        return handle(cx).0;
    }
    let door = cx.borrow_mut().global_mut::<Door>();
    debug_assert!(
        !door.open,
        "an input was sent inside another; a call between modules runs in the current send"
    );
    if door.open {
        // Release builds get past the assert: run inside the outer send, whose one commit and
        // drain cover this input's writes and Notices too, and log the bug for the report.
        tracing::error!("An input was sent inside another; it ran in the outer send");
        return handle(cx).0;
    }
    door.open = true;
    let (handled, taken) = handle(cx);
    let app: &mut App = cx.borrow_mut();
    let door = app.global_mut::<Door>();
    door.open = false;
    let mut committed = std::mem::take(&mut door.committed);
    if !taken && door.reloaded.is_empty() && committed.is_empty() {
        return handled;
    }
    let reloaded = std::mem::take(&mut door.reloaded);
    let announcer = match &door.ledger {
        Some((commit, announcer)) => {
            committed.merge(commit.commit());
            Some(announcer.clone())
        }
        None => None,
    };
    let shell = door.shell.clone();
    app.defer(move |cx| {
        // Gone with the window, so there is nothing left to reload into or show the Notices on.
        let _ = shell.update(cx, |shell, _| shell.reload_cascades(&committed.cascaded));
        let changed = changed(&committed, reloaded);
        if let Some(announcer) = announcer.filter(|_| !changed.is_empty()) {
            announcer.update(cx, |announcer, cx| announcer.announce(changed, cx));
        }
        let _ = shell.update(cx, |shell, cx| {
            shell.refresh_rail_counts(false, cx);
            // The input's changes become its one History entry, named by its Presenters'
            // `Notice::Changed`s, before the rest of its Notices show.
            shell.close_history(crate::notices::take_changed());
            shell.drain_notices(cx);
            cx.notify();
        });
    });
    handled
}

/// Every domain an input changed: those `committed` wrote or cascaded into, and those `reloaded`.
fn changed(committed: &Committed, mut reloaded: BTreeSet<Domain>) -> BTreeSet<Domain> {
    reloaded.extend(committed.wrote.iter().chain(&committed.cascaded));
    reloaded
}

/// What the Shell's global keymap made of a key (step 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Offered {
    /// It took the key; `true` when the window needs redrawing.
    Took(bool),
    /// Not the Shell's to take first: `chord` goes on to the module, with the command the Shell
    /// falls back on if it doesn't take it.
    Passed {
        chord: String,
        fallback: Option<ShellCommand>,
    },
}

/// The steps a key is offered to, which the Shell implements over its own state. A step answers
/// `Some(redraw)` once it takes the key and `None` to pass it on.
pub(crate) trait KeyRoute {
    /// Step 0: the focused text field takes the text keys before its host does.
    fn text_field(&mut self) -> Option<bool>;

    /// Step 1: an open Dialog takes every key.
    fn dialog(&mut self) -> Option<bool>;

    /// Step 2: a mode, the Shell's or one the View entered, takes every key.
    fn mode(&mut self) -> Option<bool>;

    /// Step 3: the global keymap.
    fn global(&mut self) -> Offered;

    /// Step 4: the focused module's keymap, by `chord`, which may be a whole sequence (`g g`).
    /// Whether it took the key.
    fn module(&mut self, chord: &str) -> bool;

    /// Step 5: no step took the key, so the Shell's `fallback`, if it has one. Whether the window
    /// needs redrawing.
    fn fall_back(&mut self, fallback: Option<ShellCommand>) -> bool;
}

/// Offers a key to each step of `route` in order, until one takes it. Returns whether the window
/// needs redrawing.
pub(crate) fn route_key(route: &mut impl KeyRoute) -> bool {
    if let Some(redraw) = route.text_field() {
        return redraw;
    }
    if let Some(redraw) = route.dialog() {
        return redraw;
    }
    if let Some(redraw) = route.mode() {
        return redraw;
    }
    let (chord, fallback) = match route.global() {
        Offered::Took(redraw) => return redraw,
        Offered::Passed { chord, fallback } => (chord, fallback),
    };
    if route.module(&chord) {
        return true;
    }
    route.fall_back(fallback)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use gpui::{AppContext as _, TestAppContext};
    use lib_list_cursor::Step;

    use super::*;

    /// A route whose steps take the key from `taker` on, recording each step it was offered to.
    struct Steps {
        taker: &'static str,
        chord: &'static str,
        asked: Vec<&'static str>,
    }

    impl Steps {
        fn taken_by(taker: &'static str) -> Self {
            Self {
                taker,
                chord: "j",
                asked: Vec::new(),
            }
        }

        fn ask(&mut self, step: &'static str) -> bool {
            self.asked.push(step);
            self.taker == step
        }
    }

    impl KeyRoute for Steps {
        fn text_field(&mut self) -> Option<bool> {
            self.ask("text_field").then_some(true)
        }

        fn dialog(&mut self) -> Option<bool> {
            self.ask("dialog").then_some(true)
        }

        fn mode(&mut self) -> Option<bool> {
            self.ask("mode").then_some(true)
        }

        fn global(&mut self) -> Offered {
            if self.ask("global") {
                return Offered::Took(true);
            }
            Offered::Passed {
                chord: self.chord.to_string(),
                fallback: Some(ShellCommand::Move(Step::Next)),
            }
        }

        fn module(&mut self, _chord: &str) -> bool {
            self.ask("module")
        }

        fn fall_back(&mut self, _fallback: Option<ShellCommand>) -> bool {
            self.ask("fall_back")
        }
    }

    /// The route's six steps: the focused text field, dialog, mode, global, module and fall-back.
    /// There is no View step after the module's: every View is a module (#1100).
    #[test]
    fn each_step_is_asked_in_order_and_the_first_to_take_the_key_ends_it() {
        let order = [
            "text_field",
            "dialog",
            "mode",
            "global",
            "module",
            "fall_back",
        ];
        for (index, taker) in order.into_iter().enumerate() {
            let mut steps = Steps::taken_by(taker);
            assert!(route_key(&mut steps), "{taker}");
            assert_eq!(steps.asked, order[..=index], "{taker}");
        }
    }

    #[test]
    fn a_sequence_takes_the_same_steps_as_a_single_key() {
        let mut steps = Steps::taken_by("fall_back");
        steps.chord = "g g";

        route_key(&mut steps);

        assert_eq!(
            steps.asked,
            [
                "text_field",
                "dialog",
                "mode",
                "global",
                "module",
                "fall_back"
            ]
        );
    }

    #[test]
    fn a_key_the_focused_text_field_takes_never_reaches_the_dialog() {
        let mut steps = Steps::taken_by("text_field");

        assert!(route_key(&mut steps));

        assert_eq!(steps.asked, ["text_field"]);
    }

    #[test]
    fn a_key_the_focused_text_field_leaves_reaches_the_dialog() {
        let mut steps = Steps::taken_by("dialog");

        assert!(route_key(&mut steps));

        assert_eq!(steps.asked, ["text_field", "dialog"]);
    }

    /// A door on a counting commit, draining into no Shell.
    fn door(cx: &mut TestAppContext) -> Rc<Cell<usize>> {
        door_announcing(cx).0
    }

    /// [`door`], with the commit's set of written domains, which a test notes a write in, and the
    /// Announcer it announces through.
    fn door_announcing(
        cx: &mut TestAppContext,
    ) -> (Rc<Cell<usize>>, lib_database::Written, Entity<Announcer>) {
        let in_memory = lib_database::InMemoryCommit::default();
        let written = in_memory.written().clone();
        let commit = lib_database::CountingCommit::new(Rc::new(in_memory));
        let count = commit.count();
        let announcer = cx.new(|_| Announcer::default());
        cx.update(|cx| {
            install(WeakEntity::new_invalid(), cx);
            open_ledger(Rc::new(commit), announcer.clone(), cx);
        });
        (count, written, announcer)
    }

    /// Every `LedgerChanged` `announcer` emits from now on.
    fn heard(
        announcer: &Entity<Announcer>,
        cx: &mut TestAppContext,
    ) -> (
        Rc<std::cell::RefCell<Vec<BTreeSet<Domain>>>>,
        gpui::Subscription,
    ) {
        let heard: Rc<std::cell::RefCell<Vec<BTreeSet<Domain>>>> = Rc::default();
        let log = heard.clone();
        let subscription = cx.update(|cx| {
            cx.subscribe(
                announcer,
                move |_, event: &crate::announcer::LedgerChanged, _| {
                    std::cell::RefCell::borrow_mut(&log).push(event.what.clone());
                },
            )
        });
        (heard, subscription)
    }

    #[gpui::test]
    fn an_input_that_wrote_nothing_announces_nothing(cx: &mut TestAppContext) {
        let (_, _, announcer) = door_announcing(cx);
        let (heard, _subscription) = heard(&announcer, cx);

        cx.update(|cx| send(cx, |_| ()));
        cx.run_until_parked();

        assert!(heard.borrow().is_empty());
    }

    #[gpui::test]
    fn an_input_that_wrote_announces_every_domain_it_wrote_once(cx: &mut TestAppContext) {
        let (_, written, announcer) = door_announcing(cx);
        let (heard, _subscription) = heard(&announcer, cx);

        cx.update(|cx| {
            send(cx, |_| {
                written.note(Domain::Transactions);
                written.note(Domain::Tags);
                written.note(Domain::Transactions);
            })
        });
        cx.run_until_parked();

        assert_eq!(
            *heard.borrow(),
            [BTreeSet::from([Domain::Tags, Domain::Transactions])]
        );
    }

    #[gpui::test]
    fn a_rollback_announces_the_domains_it_reloaded(cx: &mut TestAppContext) {
        let (_, _, announcer) = door_announcing(cx);
        let (heard, _subscription) = heard(&announcer, cx);

        cx.update(|cx| send(cx, |cx| reloaded(Domain::Budgets, cx)));
        cx.run_until_parked();

        assert_eq!(*heard.borrow(), [BTreeSet::from([Domain::Budgets])]);
    }

    #[test]
    fn what_changed_is_every_domain_written_cascaded_or_reloaded_once() {
        let committed = Committed {
            wrote: vec![Domain::Payees, Domain::Transactions],
            cascaded: vec![Domain::Documents],
        };

        assert_eq!(
            changed(
                &committed,
                BTreeSet::from([Domain::Transactions, Domain::Units])
            ),
            BTreeSet::from([
                Domain::Payees,
                Domain::Transactions,
                Domain::Documents,
                Domain::Units,
            ])
        );
    }

    #[gpui::test]
    fn what_an_input_commits_early_is_announced_with_its_end_commit(cx: &mut TestAppContext) {
        let (count, written, announcer) = door_announcing(cx);
        let (heard, _subscription) = heard(&announcer, cx);

        cx.update(|cx| {
            send(cx, |cx| {
                written.note(Domain::Units);
                commit_now(cx);
                written.note(Domain::Institutions);
            })
        });
        cx.run_until_parked();

        assert_eq!(count.get(), 2, "the early commit and the end one");
        assert_eq!(
            *heard.borrow(),
            [BTreeSet::from([Domain::Institutions, Domain::Units])]
        );
    }

    #[gpui::test]
    fn a_send_commits_once_after_handle_whether_or_not_it_wrote(cx: &mut TestAppContext) {
        let count = door(cx);

        let seen = cx.update(|cx| {
            send(cx, |cx| {
                assert!(sending(cx), "handle runs inside the send");
                count.get()
            })
        });

        assert_eq!(seen, 0, "the commit comes after handle");
        assert_eq!(count.get(), 1);
        assert!(!cx.update(|cx| sending(cx)));
    }

    #[gpui::test]
    fn an_offer_declined_commits_nothing_and_one_taken_commits_once(cx: &mut TestAppContext) {
        let count = door(cx);

        cx.update(|cx| offer(cx, |_| ((), false)));
        assert_eq!(count.get(), 0, "a declined input leaves no trace");

        cx.update(|cx| offer(cx, |_| ((), true)));
        assert_eq!(count.get(), 1);
        assert!(!cx.update(|cx| sending(cx)));
    }

    #[gpui::test]
    fn an_offer_declined_after_a_reload_announces_it_with_itself(cx: &mut TestAppContext) {
        let (_, written, announcer) = door_announcing(cx);
        let (heard, _subscription) = heard(&announcer, cx);

        cx.update(|cx| offer(cx, |cx| (reloaded(Domain::Budgets, cx), false)));
        cx.run_until_parked();
        cx.update(|cx| send(cx, |_| written.note(Domain::Tags)));
        cx.run_until_parked();

        assert_eq!(
            *heard.borrow(),
            [
                BTreeSet::from([Domain::Budgets]),
                BTreeSet::from([Domain::Tags])
            ]
        );
    }

    #[cfg(debug_assertions)]
    #[gpui::test]
    #[should_panic(expected = "an input was sent inside another")]
    fn a_send_inside_a_send_is_refused(cx: &mut TestAppContext) {
        door(cx);

        cx.update(|cx| send(cx, |cx| send(cx, |_| ())));
    }

    /// Release builds skip the `debug_assert!`, so a nested `send` must still leave the one commit
    /// to the outer one. Run with `cargo test --release`.
    #[cfg(not(debug_assertions))]
    #[gpui::test]
    fn a_send_inside_a_send_runs_inline_and_the_outer_send_commits_once(cx: &mut TestAppContext) {
        let count = door(cx);

        let seen = cx.update(|cx| {
            send(cx, |cx| {
                let inner = send(cx, |cx| {
                    assert!(sending(cx), "the inner handle runs inside the outer send");
                    count.get()
                });
                assert!(sending(cx), "the inner send leaves the door open");
                (inner, count.get())
            })
        });

        assert_eq!(seen, (0, 0), "nothing commits until the outer handle ends");
        assert_eq!(count.get(), 1);
        assert!(!cx.update(|cx| sending(cx)));
    }
}
