//! The [`Trail`], the top bar's Back/Forward history: the places the person left, as a browser
//! keeps them. Apart from `NavState` (#1961), which holds only where the person is now, so the
//! Shell's Presenter takes a snapshot of the place it is leaving and hands it in, reading the place
//! in Settings from the Client's Settings frame only as Settings is left or stepped from. `S` is
//! the Client's place in Settings: a page, or a place that isn't one, such as the Desktop's
//! Settings index (#1948). The frame owns it; the Trail holds only the snapshots it was handed
//! (#1954).

use crate::navigation::Noun;

/// One place in the Back/Forward history: a noun, or for Settings a snapshot of where in it the
/// person was, read from the Client's Settings frame as the snapshot was taken (#1954).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place<S> {
    Noun(Noun),
    Settings(S),
}

impl<S> Place<S> {
    /// The noun showing at this place: Settings for a place in it.
    pub fn noun(&self) -> Noun {
        match self {
            Self::Noun(noun) => *noun,
            Self::Settings(_) => Noun::Settings,
        }
    }
}

/// How far Back reaches: enough for any session's wandering without growing for ever.
const HISTORY_LIMIT: usize = 50;

/// The places Back and Forward step through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trail<S> {
    /// The places left, most recent last, capped at `HISTORY_LIMIT`.
    back: Vec<Place<S>>,
    /// The places Back stepped away from, most recent last, for Forward to return to.
    forward: Vec<Place<S>>,
}

impl<S> Default for Trail<S> {
    fn default() -> Self {
        Self {
            back: Vec::new(),
            forward: Vec::new(),
        }
    }
}

impl<S> Trail<S> {
    /// A step away from `place`: Back returns there, and Forward's places are dropped, as a
    /// browser's navigation drops them.
    pub fn record(&mut self, place: Place<S>) {
        if self.back.len() == HISTORY_LIMIT {
            self.back.remove(0);
        }
        self.back.push(place);
        self.forward.clear();
    }

    /// The person moved within Settings, leaving `left`: a step whose Back returns there. The
    /// Client's Settings frame announces each move with the place it left.
    pub fn settings_moved(&mut self, left: S) {
        self.record(Place::Settings(left));
    }

    /// Back from `here`, which Forward then returns to. The place to land on, `None` when there's
    /// nowhere to go back to, leaving the Trail as it was. `here` is asked only for a step, since
    /// for Settings it is a live read of the Client's frame (#1975).
    pub fn back(&mut self, here: impl FnOnce() -> Place<S>) -> Option<Place<S>> {
        let place = self.back.pop()?;
        self.forward.push(here());
        Some(place)
    }

    /// Forward from `here`, undoing the last [`Self::back`]. The place to land on, `None` once
    /// nothing is ahead. `here` is asked only for a step, as for [`Self::back`].
    pub fn forward(&mut self, here: impl FnOnce() -> Place<S>) -> Option<Place<S>> {
        let place = self.forward.pop()?;
        self.back.push(here());
        Some(place)
    }

    /// Drops every place, Back's and Forward's. `:close` calls it: the places visited were on the
    /// closed Ledger, so with none open Back must not reach them.
    pub fn forget(&mut self) {
        self.back.clear();
        self.forward.clear();
    }

    pub fn can_go_back(&self) -> bool {
        !self.back.is_empty()
    }

    pub fn can_go_forward(&self) -> bool {
        !self.forward.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A Client's Settings pages, as the Trail steps between them.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Page {
        General,
        Units,
    }

    type Trail = super::Trail<Page>;

    #[test]
    fn back_then_forward_returns_the_places_in_order() {
        let mut trail = Trail::default();
        trail.record(Place::Noun(Noun::Dashboard));
        trail.record(Place::Settings(Page::General));

        assert_eq!(
            trail.back(|| Place::Noun(Noun::Bills)),
            Some(Place::Settings(Page::General))
        );
        assert_eq!(
            trail.back(|| Place::Settings(Page::Units)),
            Some(Place::Noun(Noun::Dashboard))
        );
        assert_eq!(trail.back(|| Place::Noun(Noun::Dashboard)), None);
        assert!(!trail.can_go_back());

        assert_eq!(
            trail.forward(|| Place::Noun(Noun::Dashboard)),
            Some(Place::Settings(Page::Units)),
            "Back recorded the place it left for Forward"
        );
        assert_eq!(
            trail.forward(|| Place::Settings(Page::General)),
            Some(Place::Noun(Noun::Bills))
        );
        assert_eq!(trail.forward(|| Place::Noun(Noun::Bills)), None);
        assert_eq!(
            trail.back(|| Place::Noun(Noun::Bills)),
            Some(Place::Settings(Page::General)),
            "Forward recorded the place it left for Back"
        );
    }

    #[test]
    fn recording_drops_forward() {
        let mut trail = Trail::default();
        trail.record(Place::Noun(Noun::Dashboard));
        trail.back(|| Place::Noun(Noun::Bills));
        assert!(trail.can_go_forward());

        trail.record(Place::Noun(Noun::Dashboard));

        assert!(!trail.can_go_forward());
        assert_eq!(trail.forward(|| Place::Noun(Noun::Budgets)), None);
    }

    #[test]
    fn the_cap_drops_the_oldest() {
        let mut trail = Trail::default();
        trail.record(Place::Noun(Noun::Dashboard));
        for _ in 1..HISTORY_LIMIT {
            trail.record(Place::Noun(Noun::Bills));
        }
        trail.record(Place::Noun(Noun::Budgets));

        let mut oldest = None;
        let mut steps = 0;
        while let Some(place) = trail.back(|| Place::Noun(Noun::Reports)) {
            oldest = Some(place);
            steps += 1;
        }
        assert_eq!(steps, HISTORY_LIMIT);
        assert_eq!(
            oldest,
            Some(Place::Noun(Noun::Bills)),
            "the Dashboard dropped"
        );
    }

    #[test]
    fn a_move_in_settings_records_the_place_left() {
        let mut trail = Trail::default();
        trail.record(Place::Noun(Noun::Dashboard));
        trail.back(|| Place::Noun(Noun::Bills));

        trail.settings_moved(Page::Units);

        assert!(!trail.can_go_forward());
        assert_eq!(
            trail.back(|| Place::Settings(Page::General)),
            Some(Place::Settings(Page::Units))
        );
    }

    #[test]
    fn forgetting_leaves_nowhere_to_go_back_or_forward() {
        let mut trail = Trail::default();
        trail.record(Place::Noun(Noun::Dashboard));
        trail.record(Place::Noun(Noun::Bills));
        trail.back(|| Place::Noun(Noun::Reports));

        trail.forget();

        assert!(!trail.can_go_back());
        assert!(!trail.can_go_forward());
    }
}
