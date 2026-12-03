# Both Clients' palettes run on `lib-shell` over the shared keymaps

The [Command palettes map](https://github.com/IanTeda/Personal-Ledger/issues/1571) settles that the Desktop and the TUI list one Command set and that their palettes behave the same: ranking, Tab completion, history, headers at rest, Unavailable rows, the scroll bar and the "N more" line. Today they share neither. The Desktop runs on `lib-shell`'s `PalettePresenter` (#1063) and lists the `Listed` bindings of the keymaps ([ADR-0037](0037-desktop-view-entities-render-and-handle-their-own-input.md)'s 2026-10-30 amendment) plus a `COMMANDS` table of its own; the TUI runs its own popup in `bin-tui/src/popup/command/` over a hand-written registry of 76 Commands, with an Argument preview and a "not yet built" flash the Desktop lacks. Decided in the grilling of [Does the TUI's palette move onto lib-shell's PalettePresenter](https://github.com/IanTeda/Personal-Ledger/issues/1575).

## Decision

- **The TUI's palette moves onto `PalettePresenter` ahead of its redesign.** A named exception to "nothing new moves on the TUI" until [#805](https://github.com/IanTeda/Personal-Ledger/issues/805): `bin-tui` holds a `PalettePresenter` directly, without the rest of the Shell's Presenter, sends it the `TextEdit`s and Dialog keymap chords its Units Dialogs already translate, and only draws its view model. Its popup state, matching, history and registry are deleted. `bin_tui` may already depend on `lib_shell` and `lib_settings`.
- **The keymap is the table for both Clients.** Every Command is a `Listed` binding in a shared keymap, and a binding may be listed with no key. The Shell's Commands (`open`, `new`, `close`, `exit`, the `toasts` Commands, …) are in `lib-shell`'s global keymap; a noun jump, built or not, comes from `lib-shell`'s `Noun`; `settings <page>`, `theme <name>` and `appearance <mode>` are in a `lib-settings` keymap; a module's are in its feature crate's keymap. Neither Client keeps a table of its own: the Desktop's `COMMANDS` and the TUI's `commands/` go.
- **Arguments are declared on the binding.** `lib_viper::keymap::Binding` and `Palette::Listed` carry a list of Arguments, each a placeholder (`<name>`, `[period]`), whether it is optional, and a preview Message, in place of `takes_argument`, and `PaletteEntry` carries them to the palette, so the key, the row and the run can't disagree.
- **The listing is the whole Command set, always.** A Client lists every shared keymap under `[keybindings]`, whether or not it hosts the page; hosting decides only availability. Running a Command still reaches the hosted page's keymap by name.
- **Unavailable is an enum on each entry.** `PaletteEntry` carries `unavailable: Option<Unavailable>`, a `lib-shell` enum (`NoOpenLedger`, `NotYetBuilt`) whose reasons are `lib-shell` Messages, so both Clients word them alike. The Client sets it when it rebuilds the entries: on `[keybindings]` changing, the Ledger opening or closing, and a page being hosted or not. Select on an Unavailable row is `Ignored`. A new reason is a new variant.
- **`lib-shell` builds the entries and owns the groups.** One builder takes `(CommandGroup, Listed bindings)` pairs and the availability; `CommandGroup` is a `lib-shell` enum with a header Message per group, matching `docs/commands.md`'s tables. `lib-shell` still depends on no feature crate: the Client passes their bindings in.
- **The view model holds the scroll window.** The Client passes how many rows it can show, and `PaletteViewModel` returns the visible rows, the "N more" count and the scroll bar thumb's place and size, which each Client only draws.
- **Descriptions are the binding's Message.** A Command's description is a Message in the crate that owns its binding; no `bin-*` Catalogue holds one.
- **One test keeps `docs/commands.md` honest.** A `bin-desktop` test reads the page's Command, Shortcut key and Ledger columns and fails when the shared entries disagree; since both Clients build from the same keymaps, it checks both.

## Considered Options

- **Move the TUI's palette only in its redesign (#805), keeping it in step by hand until then.** Rejected: every palette behaviour the map asks for would be built twice, and the TUI's copy thrown away.
- **Two palettes for good, kept in step through `docs/commands.md`.** Rejected: two registries and two implementations to drift.
- **A shared `const` table of the Commands no keymap has, in `lib-shell`.** Rejected: a second kind of Command beside the bindings, the split ADR-0037's amendment removed for module Commands.
- **The Presenter works out availability** from a Ledger-open flag and a "built" predicate the Client hands it. Rejected: the Client already rebuilds the entries on change, and an enum on the entry keeps the reasons closed and shared.

## Consequences

- Built in three slices, ticketed by [Slice the palette build into implementation tickets](https://github.com/IanTeda/Personal-Ledger/issues/1582): (1) Arguments on `Binding`, the Desktop drawing placeholders and the preview, leaving the TUI untouched; (2) the shared palette in `lib-shell` (`Unavailable`, `CommandGroup`, the builder, the scroll window), the Desktop's `COMMANDS` moved into the shared keymaps, its `NotYetBuilt` effect and `needs_ledger` refusal gone, and the `docs/commands.md` test, leaving the TUI on its own popup, out of step; (3) the TUI on `PalettePresenter`, its registry and `tui_command_*` Messages deleted.
- A Command the TUI has no View for is listed there as Unavailable, not left out, so the TUI's palette shows the whole set before the redesign builds it.
- A new binding chooses its `Palette` and, if listed, its group, Arguments and description Message; neither Client adds a line for it.

## Amendment: a Command not yet built is still an event, and running it shows where it will be

The group slices ([#1590](https://github.com/IanTeda/Personal-Ledger/issues/1590), [#1591](https://github.com/IanTeda/Personal-Ledger/issues/1591)) could not list a Command the Desktop hasn't built. A `Binding<E>` needs an event, and the Client decides availability per event. Decided in the grilling of [How a Command the Desktop can't run yet becomes a binding, and the events the group slices may add](https://github.com/IanTeda/Personal-Ledger/issues/1600), on 2026-12-02. The decisions above stand, except that Select on a `NotYetBuilt` row is no longer `Ignored`.

- **A Command not yet built is still an event.** Every Command and key row in `docs/commands.md` has an event variant in the crate that owns it, built or not. A Settings page has a `SettingsPage` variant, built or not. The owning Presenter's arm for an unbuilt event does nothing. Each Client's `unavailable` matches the events it can't run and returns `NotYetBuilt`, so the TUI and the Desktop can differ.
- **A screen is a `Noun` before a Client draws it.** `:accounts`, `:categories`, `:tags` and `:payees` are `Noun`s, jumped to through `lib-shell`'s global keymap. A Client that hasn't built one draws its placeholder View, and the Desktop leaves it off its rail until it is built.
- **Running a Command not yet built shows where it will be.** Each Client's key routing and palette run ask `unavailable` before sending a matched event. On `NotYetBuilt` they send nothing and instead go to one of two places:
  - an unbuilt screen, or an action in one: its `Noun`'s placeholder View, with "not yet built" centred;
  - an unbuilt action in a built View: a `lib-shell` "not yet built" Dialog over the View you're on, titled with the Command's name.

  This applies to a key and to Enter on the palette row alike. The row stays muted, and its status line still gives the reason. Enter on a `NoOpenLedger` row still does nothing. There is no Toast.

### Considered Options

- **A `lib-viper` binding with no event** for a Command not yet built. Rejected: what's built differs per Client (`:accounts` is a TUI screen), and the shared keymap can't say that.
- **A per-Client list of unbuilt Command names.** Rejected: stringly typed, and it drifts silently when a name changes.
- **A key on an unbuilt Command does nothing, or raises an Info Toast.** Rejected: the user is better served by being shown where the Command will live.
- **Each Presenter raises "not yet built" from its no-op arm.** Rejected: a shared Presenter can't know which Client hasn't built it.

## Amendment: an Argument that names a record completes from the Ledger and runs with the record

A record Argument (`accounts delete Home Loan`) ran as if left out: the palette knew neither which records it could name nor how to hand one to the module. Decided in the grilling of [Where record Arguments get their names, and how a run receives the record](https://github.com/IanTeda/Personal-Ledger/issues/1612), on 2026-12-02, and built in [#1598](https://github.com/IanTeda/Personal-Ledger/issues/1598). The decisions above stand.

- **The binding says what kind of record.** `lib-viper`'s `Argument` gains `record: Option<RecordKind>`, a `lib-viper` enum with one variant per kind the reference names: Account, Category, Unit, Tag, Payee, Location, Institution, Budget, BillPlan and DocumentType. Each binding sets its own, so `into` is a Tag on one Command and a Category on another.
- **Names come from one Shell read port.** `lib-shell`'s `PaletteRecords` gives a kind's records as name and `RowID`, inactive ones included; a Unit is named by its code. `lib-database`'s `StoredShellReads` answers it over the stores, as it answers `ShellRailCounts`, and both Clients hand it to the palette as a Ledger opens or closes, so a name completes whether or not its Command's page is hosted.
- **The Shell resolves the name; the binding builds the event from the value.** A binding's Argument constructor takes the resolved values, `ArgumentValue::Record(RowID)` for a record Argument and `ArgumentValue::Text` for a free one (`name`, `amount`, `path`), and `PaletteRun` carries them. A record Command's existing event variant gains `Option<RowID>` (as its typed id), `None` meaning the selected row as its key does; the module selects the row named and runs as its key does.
- **Matching.** Tab completes the Argument being typed to the first name, in name order, that it begins, ignoring case. Enter needs a name exactly, ignoring case: one matching no record is refused on the palette's status line ("no account named …"), the palette stays open and no event is sent. The Argument preview shows the resolved record's own name, or that refusal.
- **Quoting.** A name with spaces that isn't the last Argument is wrapped in double quotes by Tab (`tags merge "Work trip" Travel`), and the Argument split honours quotes; the last Argument takes the rest of the line, spaces and all.
- **Built in three slices.** `accounts delete` (the Desktop) and `units delete` (the TUI) proved it; [Every record Argument completes and runs](https://github.com/IanTeda/Personal-Ledger/issues/1613) passes every other record Argument to its module the same way, a page reusing its row event (`EditRow`, `DeleteRow`) where it has one and a verb with no row event gaining an `Option` of the typed id. A Command whose page a Client hasn't built stays "not yet built" there, its record still completing. `[path]` is no Argument: `:open` and `:new` open the file explorer, and the TUI, which has none, acts on its configured Ledger file.

### Considered Options

- **A read port per domain that the Shell queries.** Rejected: ten ports for one question, each wired through both Clients.
- **Each Client handing `PalettePresenter` a completion source per Argument kind.** Rejected: both Clients would build the same sources, and the TUI before it hosts the pages.
- **Each module's Presenter answering for its own Arguments.** Rejected: a name would complete only while its page is hosted, and each module would resolve and refuse a name its own way, as Accounts did with its own status messages.
- **The module resolving the typed name** rather than the Shell. Rejected: the refusal would come after the page was shown, and every module would repeat the matching.

## Amendment: "not yet built" is marked on the binding, and the Client answers only for the pages it draws

Each Client kept its own hand-written list of the Commands whose shared Presenter has no run, and the lists could drift from the Presenters with no test failing. Decided in [Whether a binding carries "not yet built" itself](https://github.com/IanTeda/Personal-Ledger/issues/1629), on 2026-12-03, and built in [#1630](https://github.com/IanTeda/Personal-Ledger/issues/1630). The decisions above stand, except that the first amendment's "a `lib-viper` binding can't say what's built" now holds only for a page a Client doesn't draw.

- **Two facts, two homes.** "Not yet built" comes from the binding's mark for a module Command whose shared Presenter has no run, and from the Client for a page it doesn't draw.
- **The mark.** `lib_viper::keymap::Binding` has `not_yet_built: bool`, false by default, set by the chained `const fn not_yet_built(self)` on a hidden or listed binding. `KeyBound`, `lib-shell`'s `Listing` and the Desktop's `PageBinding` carry it, and `list_entries` lists a marked binding `NotYetBuilt` whatever the Client's availability function says. The Desktop's key route reads the same mark before it asks `CommandEffect::unavailable`.
- **The drift test.** Each feature crate with a marked binding sends every marked binding's event to its Presenter over the fakes and asserts the view model is unchanged and nothing was written or routed, so giving a marked event a run fails until its mark goes. The other direction, an unmarked event that does nothing, stays a code-review matter, visible by the Presenter's empty arm and its "not built yet" comment.
- **What the Client still answers.** The Desktop: a jump to a placeholder `Noun`, any Command on a placeholder page (Balance checks, whose bindings stay unmarked) and a Settings page not in `SettingsPage::ALL`. The TUI: the pages it draws (a jump through `built_view`, Units on the shared Presenter, its legacy Settings pages), and on a legacy Settings page, which draws the TUI's own form rather than the shared Presenter, its own run list (Sync server edit and Git backup edit, until #805); `:colour-theme` and `:colour-appearance` stay unbuilt.

### Considered Options

- **Keep a list per Client.** Rejected: the Desktop's list repeated what the Presenters' empty arms already said, and nothing failed when they disagreed.
- **One flag per Client on the binding.** Rejected: a feature crate can't name the Clients, and what a Client draws is its own fact.

## Amendment: the Command set is listed once, in `lib-commands`

On 2026-12-03, decided in [#1650](https://github.com/IanTeda/Personal-Ledger/issues/1650) and built in [#1656](https://github.com/IanTeda/Personal-Ledger/issues/1656): both Clients' Command listing (the page list, the Settings and Colour Commands, each Settings page's group) lives in one composition crate, `lib-commands`, which only the two Clients depend on, and one reference test there holds `docs/commands.md` to it. Not `lib-shell`: the Shell reaches no module, and its palette is generic over the Settings page so it never names one; listing every module's keymap there would reverse that rule and rebuild the Shell on every keymap change. `lib-commands` stops at `Listing`s, so each Client keeps its own not-yet-built rule and its `list_entries` call; the TUI clears the marks on its legacy Settings pages over `module_pages`' result before `listings_over` (until #805).

## Amendment: `lib-shell` owns the availability order, `lib-commands` the Ledger rule

On 2026-12-04, decided in [#1658](https://github.com/IanTeda/Personal-Ledger/issues/1658) and built in [#1663](https://github.com/IanTeda/Personal-Ledger/issues/1663). "Can this Command run?" was answered across about ten functions: `lib-shell`'s `unavailable_of` let a binding's mark win, `PaletteEffect::unavailable` put not yet built before no Ledger, both Clients passed the same adapter over it, and a `settings_page` closure was threaded through three `needs_ledger` methods. `ShellPresenter::jump` then re-checked the Ledger, so on the Desktop with none open `:balance-checks` was listed not yet built but `Enter` refused it with "No Ledger open".

- **`lib-shell` owns the whole order**, in `unavailable_of`: the binding's mark, then the Client's not-yet-built answer, both `NotYetBuilt` whatever the Ledger, then needing a Ledger with none open, `NoOpenLedger`. `PalettePresenter::new`, and `ShellPresenter::new` on the Desktop, take `Availability<E> { not_yet_built: fn(&E) -> bool, needs_ledger: fn(&E) -> bool }`, plain `fn` pointers.
- **`lib-commands` owns the concrete Ledger rule**, `lib_commands::needs_ledger(&Effect)`: one match over `lib_settings::SettingsPage`, a Shell Command by `ShellCommand::needs_ledger`, a Settings page by `SettingsPage::needs_ledger`, a module Command by its page (a Settings page by the same, a screen or placeholder by its `Noun`), and a Colour Command never. `lib_commands::availability(not_yet_built)` pairs it with the Client's answer.
- **A Client hands only its not-yet-built answer**: each builds its palette with `lib_commands::availability(not_yet_built)`, the TUI's still hand-written (`legacy_run`, `pages_as_drawn`) until a later slice derives it from its run table. `PaletteEffect::unavailable`, `PaletteEffect::needs_ledger`, `ClientCommand::needs_ledger` and `ActiveView::needs_ledger` are gone; `Noun::needs_ledger`, `ShellCommand::needs_ledger` and `SettingsPage::needs_ledger` stay, read by the rail's `Enter` and the Settings frame.
- **A not-yet-built placeholder shows whatever the Ledger**, as `GLOSSARY.md`'s Unavailable says and the TUI already did: `jump`'s Ledger guard is gone, since `run_palette` and `resolve` reach it only after `ShellPresenter::gate` has passed, and the Desktop draws a placeholder Noun's placeholder with no Ledger open too. The rail's `Enter` still refuses a Noun needing a Ledger with none open.
