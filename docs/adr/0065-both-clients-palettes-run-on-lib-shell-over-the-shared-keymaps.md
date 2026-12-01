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
