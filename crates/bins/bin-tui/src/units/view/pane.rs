//! The detail pane the Units View docks at X-Large (TUI-055, DESKTOP-125): `lib-units`' `DetailPane`
//! drawn as rows down a 53-column column at the View's right edge. Its groups, facts and ACTIVITY
//! are the Presenter's; this file only lays them out.
//!
//! The pane is the focused table's (#1869): it follows that table's selection and has no focus,
//! so it adds no keys. In place of the Desktop's buttons each group names the keys that act on the
//! selected row. A button no key reaches from the selection is left out, and a Unit's PRICE SOURCE
//! names `tab` too, which moves to the Price Sources table.

use lib_prices::presenter::PriceSourcesTableEvent;
use lib_units::keymap::{FETCH_NOW, NEXT_TABLE, OPEN, OPEN_SOURCE, SET_PRICE, TEST_SOURCE};
use lib_units::presenter::{
    AccountLine, AccountsGroup, ActivityGroup, DetailPane, Fact, MenuAction, PaneButton, PaneGroup,
    PriceGroup, SourceGroup, UnitGroup, UnitsPageEvent, UnitsRow, ValueLine, ValuesGroup,
};
use lib_units::{PriceSourceId, UnitId};
use lib_viper::keymap::{DELETE, EDIT, Keymap, REACTIVATE};
use ratatui::{
    Frame,
    layout::Rect,
    text::{Line, Span},
};

use crate::colours::Colours;
use crate::view::detail_pane::{self, Row, bold, dim, heading};

pub use crate::view::detail_pane::WIDTH;

/// What the pane needs beyond the Presenter's `DetailPane` to name its keys.
pub struct PaneKeys<'a, E> {
    /// The Units keymap, which both tables read their keys through.
    pub keymap: &'a Keymap<UnitsPageEvent>,
    /// The command whose key does what a button's event does with the table's selection, `None`
    /// where no key reaches it.
    pub command: &'a dyn Fn(&E) -> Option<&'static str>,
    /// What `tab` moves to, the Price Sources table's heading.
    pub sources: &'a str,
}

/// Draws `pane` in `area`, behind a left border. Rows past the bottom clip.
pub fn render<E>(
    frame: &mut Frame<'_>,
    area: Rect,
    pane: &DetailPane<E>,
    keys: &PaneKeys<'_, E>,
    c: &Colours,
) {
    let mut rows = Vec::new();
    // The View's weekly prices region already draws PRICE HISTORY beside the pane.
    let groups = pane
        .groups
        .iter()
        .filter(|group| !matches!(group, PaneGroup::History(_)));
    for (index, group) in groups.enumerate() {
        if index > 0 {
            rows.push(Row::Blank);
        }
        match group {
            PaneGroup::Unit(group) => unit_rows(&mut rows, group, keys, c),
            PaneGroup::History(_) => {}
            PaneGroup::Source(group) => source_rows(&mut rows, group, keys, c),
            PaneGroup::Price(group) => price_rows(&mut rows, group, c),
            PaneGroup::Accounts(group) => accounts_rows(&mut rows, group, c),
            PaneGroup::Values(group) => values_rows(&mut rows, group, c),
            PaneGroup::Activity(group) => activity_rows(&mut rows, group, c),
        }
    }
    detail_pane::render(frame, area, rows, c);
}

fn fact(fact: &Fact, c: &Colours) -> Row {
    detail_pane::fact(&fact.label, vec![Span::raw(fact.value.clone())], c)
}

/// The keys under a group: each button that a key reaches from the selection, `extra` after them.
fn key_row<E>(
    rows: &mut Vec<Row>,
    buttons: &[PaneButton<E>],
    extra: Option<(String, String)>,
    keys: &PaneKeys<'_, E>,
    c: &Colours,
) {
    let named = buttons
        .iter()
        .filter_map(|button| {
            let chord = keys.keymap.chord((keys.command)(&button.event)?)?;
            Some((chord.to_string(), button.label.clone()))
        })
        .chain(extra)
        .filter(|(chord, _)| !chord.is_empty())
        .collect();
    detail_pane::key_row(rows, named, c);
}

/// The command whose key does what the Units table's `event` does with the Unit `selected`
/// selected, or `None` when no key reaches it from there.
pub fn unit_command(event: &UnitsPageEvent, selected: Option<UnitId>) -> Option<&'static str> {
    let on = |unit: UnitId| selected == Some(unit);
    match event {
        // On a Unit not on this device `p` adds the source its link names (the TUI mockup's `p`).
        UnitsPageEvent::AddLinkedSource(unit) => on(*unit).then_some(SET_PRICE),
        UnitsPageEvent::OpenSource(Some(unit)) => on(*unit).then_some(OPEN_SOURCE),
        UnitsPageEvent::Action(action, UnitsRow::Unit(unit)) if on(*unit) => match action {
            MenuAction::Prices => Some(OPEN),
            MenuAction::EditUnit => Some(EDIT),
            MenuAction::DeleteUnit => Some(DELETE),
            MenuAction::ReactivateUnit => Some(REACTIVATE),
            MenuAction::SetPrice => Some(SET_PRICE),
            MenuAction::FetchNow => Some(FETCH_NOW),
            // On a Unit `t` tests the source its link names.
            MenuAction::TestSource => Some(TEST_SOURCE),
            MenuAction::EditSource | MenuAction::DeleteSource => None,
        },
        _ => None,
    }
}

/// The command whose key does what the Price Sources table's `event` does with the source
/// `selected` selected, or `None` when no key reaches it from there.
pub fn source_command(
    event: &PriceSourcesTableEvent,
    selected: Option<PriceSourceId>,
) -> Option<&'static str> {
    let PriceSourcesTableEvent::Action(action, source) = event else {
        return None;
    };
    if selected != Some(*source) {
        return None;
    }
    match action {
        MenuAction::EditSource => Some(EDIT),
        MenuAction::DeleteSource => Some(DELETE),
        MenuAction::FetchNow => Some(FETCH_NOW),
        MenuAction::TestSource => Some(TEST_SOURCE),
        _ => None,
    }
}

fn unit_rows<E>(rows: &mut Vec<Row>, group: &UnitGroup<E>, keys: &PaneKeys<'_, E>, c: &Colours) {
    heading(rows, &group.heading, c);
    rows.push(Row::Text(bold(group.title.clone())));
    rows.push(Row::Text(dim(group.meta.clone(), c)));
    rows.extend(group.facts.iter().map(|f| fact(f, c)));
    key_row(rows, &group.buttons, None, keys, c);
}

fn source_rows<E>(
    rows: &mut Vec<Row>,
    group: &SourceGroup<E>,
    keys: &PaneKeys<'_, E>,
    c: &Colours,
) {
    heading(rows, &group.heading, c);
    if let Some(title) = &group.title {
        rows.push(Row::Text(bold(title.clone())));
    }
    if let Some(meta) = &group.meta {
        rows.push(Row::Text(dim(meta.clone(), c)));
    }
    rows.extend(group.facts.iter().map(|f| fact(f, c)));
    if let Some(note) = &group.note {
        rows.push(Row::Note(note.clone()));
    }
    if let Some(attribution) = &group.attribution {
        rows.push(Row::Note(attribution.clone()));
    }
    // A group with no title is a selected Unit's link, whose source `tab` reaches.
    let to_sources = group.title.is_none().then(|| {
        let chord = keys.keymap.hint_chord(NEXT_TABLE);
        (chord.to_string(), keys.sources.to_string())
    });
    key_row(rows, &group.buttons, to_sources, keys, c);
}

fn price_rows(rows: &mut Vec<Row>, group: &PriceGroup, c: &Colours) {
    heading(rows, &group.heading, c);
    rows.extend(group.facts.iter().map(|f| fact(f, c)));
    if let Some(empty) = &group.empty {
        rows.push(Row::Note(empty.clone()));
    }
}

fn accounts_rows(rows: &mut Vec<Row>, group: &AccountsGroup, c: &Colours) {
    heading(rows, &group.heading, c);
    for line in &group.rows {
        account_rows(rows, line, c);
    }
    if let Some(total) = &group.total {
        rows.push(Row::Split(
            bold(total.name.clone()),
            bold(total.balance.clone()),
        ));
        if let Some(value) = &total.value {
            rows.push(Row::Split(Line::default(), bold(value.clone())));
        }
    }
    if let Some(empty) = &group.empty {
        rows.push(Row::Note(empty.clone()));
    }
}

/// An Account: its name over its type, its balance over that balance's value.
fn account_rows(rows: &mut Vec<Row>, line: &AccountLine, c: &Colours) {
    rows.push(Row::Split(
        Line::from(line.name.clone()),
        Line::from(line.balance.clone()),
    ));
    rows.push(Row::Split(
        dim(line.kind.clone(), c),
        dim(line.value.clone().unwrap_or_default(), c),
    ));
}

fn values_rows(rows: &mut Vec<Row>, group: &ValuesGroup, c: &Colours) {
    heading(rows, &group.heading, c);
    for line in &group.rows {
        value_rows(rows, line, c);
    }
    if let Some(note) = &group.note {
        rows.push(Row::Note(note.clone()));
    }
    if let Some(empty) = &group.empty {
        rows.push(Row::Note(empty.clone()));
    }
}

/// A Unit the source prices: `code · name` over its symbol and quote, its price over its age.
fn value_rows(rows: &mut Vec<Row>, line: &ValueLine, c: &Colours) {
    rows.push(Row::Split(
        Line::from(format!("{} \u{b7} {}", line.code, line.name)),
        Line::from(line.price.clone()),
    ));
    rows.push(Row::Split(
        dim(line.detail.clone(), c),
        dim(line.age.clone().unwrap_or_default(), c),
    ));
}

/// ACTIVITY: each outcome's time in a dim column before its text, newest first, then the note.
fn activity_rows(rows: &mut Vec<Row>, group: &ActivityGroup, c: &Colours) {
    heading(rows, &group.heading, c);
    for line in &group.lines {
        rows.push(detail_pane::timed(&line.time, line.text.clone(), c));
    }
    rows.push(Row::Note(group.note.clone()));
}

#[cfg(test)]
mod tests {
    use lib_prices::COINGECKO;
    use lib_units::UnitId;

    use super::*;

    #[test]
    fn a_button_names_the_key_that_does_it_from_the_selection() {
        let btc = UnitId::SEED_BTC;
        let unit = |action| UnitsPageEvent::Action(action, UnitsRow::Unit(btc));
        let source = |action| PriceSourcesTableEvent::Action(action, COINGECKO);

        assert_eq!(
            unit_command(&unit(MenuAction::EditUnit), Some(btc)),
            Some(EDIT)
        );
        assert_eq!(
            source_command(&source(MenuAction::DeleteSource), Some(COINGECKO)),
            Some(DELETE)
        );
        assert_eq!(
            unit_command(&unit(MenuAction::TestSource), Some(btc)),
            Some(TEST_SOURCE),
            "t on a Unit tests its linked source"
        );
        assert_eq!(
            unit_command(&UnitsPageEvent::OpenSource(Some(btc)), Some(btc)),
            Some(OPEN_SOURCE),
            "o on a Unit opens its source in the Price Sources table"
        );
        assert_eq!(
            source_command(&source(MenuAction::EditSource), None),
            None,
            "a key acts only on the selection"
        );
        assert_eq!(
            unit_command(&UnitsPageEvent::NewPriceSource, Some(btc)),
            None
        );
    }
}
