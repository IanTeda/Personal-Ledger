# A select's options, choice and open list are one `lib-viper` `Select`

Twenty-one Presenters held a `lib_viper::view::SelectList`, which wrapped only an open list's highlight, and each re-implemented the rest of a select by hand: its own field-click event (`ToggleList`, `Toggle`, `ToggleCategories`, …), `Focus` arms that close the list, `move_focus` arms that commit it, a match on `SelectMove` and a `close_open_select` override, which missed a second or third select in `unit_form` and `merge_tags`. The select behaviour was tested in `view.rs` and again in each Presenter's tests. Decided in the grilling of [CORE: one deep select in lib-viper](https://github.com/IanTeda/Personal-Ledger/issues/1531), on the precedent of [ADR-0063](0063-the-text-field-model-is-the-presenters-not-the-views.md)'s `TextField`; first built in [#1533](https://github.com/IanTeda/Personal-Ledger/issues/1533).

- **One deep module, `lib_viper::select::Select<T>`.** It owns a select's options, its `chosen: Option<T>`, and whether its list is open and on which option, as `TextField` owns its text. A Presenter holds one `Select` per select; each holds its own list, and only one is open at a time because focus routes input to one select. `view(label, focused)` builds its `SelectView`, and `list()` the open list the View draws beside it.
- **One entry point per source, one outcome.** `event(SelectEvent)` takes clicks, `input(DialogInput)` the focused select's keys, and `leave()` focus moving off it, committing an open highlight. Each returns a `SelectOutcome`: `Changed` (the chosen value is now different), `Unchanged` (opened, moved, closed, or re-chose the same value) or `Ignored` (not a select input). On `Changed` the Presenter reads `chosen()` and runs its side effects.
- **One shared click event.** `SelectEvent` is `Toggle` (the field), `Dismiss` (a click outside the open list, as `esc`) and `Choose(usize)` (a row, by index; one out of range is ignored). Each module wraps it once as `Select(Field, SelectEvent)`.
- **Options change through `set_options`**, which closes the list and says whether the chosen value survived; when it didn't, nothing is chosen and the Presenter picks a default if it wants one. A value chosen at construction is kept even if it isn't offered, so a form opening on a stored value that no longer fits shows it until the options change. `choose_value(&T)` chooses directly and ignores a value that isn't an option: the TUI's step of a closed select, until its redesign (#805).
- **Focus stays the Presenter's.** `Select` knows nothing of focus. A Presenter calls `leave()` on the select losing focus before it focuses another field, on a click and on `Tab` alike.
- **`esc` through the Presenter contract.** Every `Select` implements the object-safe `OpenList` (`is_open`, `close`, `leave`). A `DialogPresenter` lists its selects through `selects(&mut self)` and `selects_ref(&self)`, both empty by default, and `close_open_select` and `steps_list` default from them: the first closes whichever select is open, the second is true while one is. `steps_list` reads from `&self`, so it needs the read twin. Only a Presenter whose `steps_list` rule differs keeps an override. A page has no such hook and closes its selects itself.

## Considered Options

- **Keep `SelectList` and fix each Presenter's copy.** Rejected: the bugs came from the copies, and the next form would copy the logic again.
- **One shared list across a Dialog's selects**, as `unit_form` had. Rejected: each select then needs the Presenter to say which one the list belongs to, and a missed case leaves a second select's list open.
- **`steps_list(&mut self)`** so one `selects` hook serves both defaults. Rejected: the Desktop host reads `steps_list` from a shared borrow of the Dialog's Entity, and the Presenters that override it today would all change signature.

## Consequences

- The select behaviour (open, toggle, wrap, commit on leave, dismiss, a row out of range, `set_options` dropping the choice) is written and tested once, in `lib-viper`; a Presenter's tests keep only its wiring and side effects.
- Leaving an open list commits its highlight everywhere, where some Presenters closed it without choosing.
- Presenters migrate one ticket at a time, `SelectList` and `Select` side by side, and the last deletes `SelectList` and `SelectMove`.
