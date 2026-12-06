use std::time::Duration;

use lib_core::Timestamp;

use crate::{History, ToastKind};

/// Toasts drawn at once; past this the oldest timed Toast is evicted (#306).
pub const MAX_VISIBLE: usize = 3;

/// The test Message for a Toast of `kind`, which both Clients hand `Toasts::raise_test`.
#[must_use]
pub fn test_text(kind: ToastKind) -> String {
    match kind {
        ToastKind::Success => lib_locale::msg::toast_test_success(),
        ToastKind::Info => lib_locale::msg::toast_test_info(),
        ToastKind::Warning => lib_locale::msg::toast_test_warning(),
        ToastKind::Error => lib_locale::msg::toast_test_error(),
    }
}

/// The Kinds the Toasts test raises, in its order (DESKTOP-184).
pub const TEST_KINDS: [ToastKind; 4] = [
    ToastKind::Success,
    ToastKind::Info,
    ToastKind::Warning,
    ToastKind::Error,
];

/// The gap between one test Toast and the next.
pub const TEST_INTERVAL: Duration = Duration::from_secs(1);

/// What the bin can show, passed in so the model never reads the Preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Display {
    /// The Client-scoped Toasts Preference (ADR-0027). Off never silences an Error.
    pub toasts_on: bool,
}

impl Default for Display {
    fn default() -> Self {
        Self { toasts_on: true }
    }
}

/// One live Toast, on the stack or in the status-line echo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toast {
    // Raise order, bumped on a merge, so "newest" is a plain comparison across stack and echo.
    seq: u64,
    history_id: u64,
    kind: ToastKind,
    text: String,
    count: u32,
    remaining: Option<Duration>,
}

impl Toast {
    pub fn kind(&self) -> ToastKind {
        self.kind
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The `×N` badge; 1 means no badge.
    pub fn count(&self) -> u32 {
        self.count
    }

    /// Time left before it expires, or `None` for a sticky Error.
    pub fn remaining(&self) -> Option<Duration> {
        self.remaining
    }

    fn is_timed(&self) -> bool {
        self.remaining.is_some()
    }

    /// Counts one more raise and restarts the timer, as a merged duplicate does.
    fn merge(&mut self, seq: u64) {
        self.seq = seq;
        self.count = self.count.saturating_add(1);
        self.remaining = self.kind.lifetime();
    }

    /// Runs the timer down; `true` once it has expired.
    fn tick(&mut self, elapsed: Duration) -> bool {
        match &mut self.remaining {
            Some(left) => {
                *left = left.saturating_sub(elapsed);
                left.is_zero()
            }
            None => false,
        }
    }
}

/// A Toast waiting to be raised once its delay has run down.
#[derive(Debug, Clone)]
struct Queued {
    delay: Duration,
    kind: ToastKind,
    text: String,
    raised_at: Timestamp,
}

/// The Toasts for one Client window: the stack, the status-line echo and the session history.
/// Each raise carries the instant the bin read it at, the history's "time last raised".
#[derive(Debug, Clone)]
pub struct Toasts {
    // Oldest first. Only the last `MAX_VISIBLE` are drawn; anything before them is a sticky
    // Error held back because every visible Toast was sticky, counted by `more_count`.
    stack: Vec<Toast>,
    // The non-Error Toast carried by the status line while Toasts are off.
    off_echo: Option<Toast>,
    history: History,
    // Raises waiting on a delay, in the order they were queued; `advance` runs them down.
    queued: Vec<Queued>,
    display: Display,
    paused: bool,
    next_seq: u64,
}

impl Default for Toasts {
    fn default() -> Self {
        Self::new(Display::default())
    }
}

impl Toasts {
    pub fn new(display: Display) -> Self {
        Self {
            stack: Vec::new(),
            off_echo: None,
            history: History::default(),
            queued: Vec::new(),
            display,
            paused: false,
            next_seq: 0,
        }
    }

    /// Raises a Toast whose Message the bin has already resolved to text. A Toast with the same
    /// Kind and text as a live one merges into it instead, and every raise is recorded in the
    /// history whatever the Preference.
    pub fn raise(&mut self, kind: ToastKind, text: impl Into<String>, raised_at: Timestamp) {
        let text = text.into();
        let seq = self.take_seq();
        let to_stack = kind == ToastKind::Error || self.display.toasts_on;

        let existing = if to_stack {
            self.stack
                .iter()
                .position(|t| t.kind == kind && t.text == text)
                .map(|i| self.stack.remove(i))
        } else {
            self.off_echo.take_if(|t| t.kind == kind && t.text == text)
        };

        let toast = match existing {
            Some(mut toast) => {
                toast.merge(seq);
                // A sticky Error can outlive 100 newer raises, so its entry may be gone.
                if !self.history.bump(toast.history_id, toast.count, raised_at) {
                    toast.history_id =
                        self.history
                            .record(kind, toast.text.clone(), toast.count, raised_at);
                }
                toast
            }
            None => {
                let history_id = self.history.record(kind, text.clone(), 1, raised_at);
                Toast {
                    seq,
                    history_id,
                    kind,
                    text,
                    count: 1,
                    remaining: kind.lifetime(),
                }
            }
        };

        if to_stack {
            self.push(toast);
        } else {
            self.off_echo = Some(toast);
        }
    }

    /// The Toasts test (DESKTOP-184): one Toast of each of [`TEST_KINDS`], [`TEST_INTERVAL`]
    /// apart, the first at once, the rest as [`Self::advance`] runs their delays down. `text` is
    /// the bin's resolved test Message for each Kind. Each goes through [`Self::raise`], so the
    /// Preference and merging apply as to any Toast; every one is stamped `raised_at`, the time
    /// the test was asked for, since the model has no wall clock.
    pub fn raise_test(&mut self, text: impl Fn(ToastKind) -> String, raised_at: Timestamp) {
        let mut delay = Duration::ZERO;
        for kind in TEST_KINDS {
            self.queued.push(Queued {
                delay,
                kind,
                text: text(kind),
                raised_at,
            });
            delay += TEST_INTERVAL;
        }
        self.raise_due();
    }

    /// The only clock: runs every live Toast's timer down by `elapsed` and drops the expired
    /// ones, then raises each queued Toast whose delay has run out. Does nothing while paused.
    pub fn advance(&mut self, elapsed: Duration) {
        if self.paused {
            return;
        }
        self.stack.retain_mut(|t| !t.tick(elapsed));
        if self.off_echo.as_mut().is_some_and(|t| t.tick(elapsed)) {
            self.off_echo = None;
        }
        for queued in &mut self.queued {
            queued.delay = queued.delay.saturating_sub(elapsed);
        }
        self.raise_due();
    }

    /// Whether anything has a timer for the bin's clock to run: a live Toast, stacked or
    /// echoed, or a queued raise.
    pub fn is_ticking(&self) -> bool {
        !self.stack.is_empty() || self.off_echo.is_some() || !self.queued.is_empty()
    }

    /// Stops the timers, for hover (Desktop) and while a modal surface is open.
    pub fn pause(&mut self) {
        self.paused = true;
    }

    pub fn resume(&mut self) {
        self.paused = false;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// `:dismiss`: removes the newest live Toast, stacked or echoed. `false` if there was none.
    pub fn dismiss_newest(&mut self) -> bool {
        let newest_stacked = self.stack.last().map(|t| t.seq);
        let echoed = self.off_echo.as_ref().map(|t| t.seq);
        match (newest_stacked, echoed) {
            (Some(s), Some(e)) if e > s => self.off_echo = None,
            (Some(_), _) => {
                self.stack.pop();
            }
            (None, Some(_)) => self.off_echo = None,
            (None, None) => return false,
        }
        true
    }

    /// The Desktop ✕: removes the Toast at `index` in [`Self::visible`]. `false` if out of range.
    pub fn dismiss_visible(&mut self, index: usize) -> bool {
        let start = self.stack.len().saturating_sub(MAX_VISIBLE);
        if index >= self.stack.len() - start {
            return false;
        }
        self.stack.remove(start + index);
        true
    }

    /// `:dismiss all` and `Ctrl+L`: removes every live Toast, held-back Errors included, and
    /// drops the Toasts test's raises still waiting, so none appears after the user cleared them.
    pub fn dismiss_all(&mut self) {
        self.stack.clear();
        self.off_echo = None;
        self.queued.clear();
    }

    /// Applies a change to the Preference. Turning Toasts off takes the showing
    /// Info, Success and Warning Toasts off the stack and moves the newest to the echo for the
    /// rest of its lifetime; turning them back on returns the echoed Toast to the stack.
    pub fn set_display(&mut self, display: Display) {
        let was_on = self.display.toasts_on;
        self.display = display;
        if was_on && !display.toasts_on {
            let (errors, others): (Vec<_>, Vec<_>) = std::mem::take(&mut self.stack)
                .into_iter()
                .partition(|t| t.kind == ToastKind::Error);
            self.stack = errors;
            self.off_echo = others.into_iter().max_by_key(|t| t.seq);
        } else if !was_on
            && display.toasts_on
            && let Some(toast) = self.off_echo.take()
        {
            self.push(toast);
        }
    }

    pub fn display(&self) -> Display {
        self.display
    }

    /// The Toasts to draw, oldest first (the bin stacks the last nearest the status line).
    pub fn visible(&self) -> &[Toast] {
        let start = self.stack.len().saturating_sub(MAX_VISIBLE);
        &self.stack[start..]
    }

    /// The `+N more` count above the stack: held-back sticky Errors.
    pub fn more_count(&self) -> usize {
        self.stack.len().saturating_sub(MAX_VISIBLE)
    }

    /// What the status-line echo shows, if anything: the Toast carried while Toasts are off.
    pub fn echo(&self) -> Option<&Toast> {
        self.off_echo.as_ref()
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    /// Raises every queued Toast whose delay has run out, in the order queued.
    fn raise_due(&mut self) {
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.queued)
            .into_iter()
            .partition(|queued| queued.delay.is_zero());
        self.queued = waiting;
        for queued in due {
            self.raise(queued.kind, queued.text, queued.raised_at);
        }
    }

    fn take_seq(&mut self) -> u64 {
        let seq = self.next_seq;
        self.next_seq += 1;
        seq
    }

    /// Pushes onto the stack, then evicts: the oldest timed visible Toast goes early; if every
    /// visible Toast is sticky the oldest simply falls out of view and waits, since an Error is
    /// never silently lost.
    fn push(&mut self, toast: Toast) {
        let visible_before = self.stack.len().saturating_sub(MAX_VISIBLE);
        let was_full = self.stack.len() - visible_before >= MAX_VISIBLE;
        self.stack.push(toast);
        if was_full
            && let Some(i) =
                (visible_before..self.stack.len() - 1).find(|&i| self.stack[i].is_timed())
        {
            self.stack.remove(i);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ToastKind::{Error, Info, Success, Warning};

    const TICK: Duration = Duration::from_millis(250);

    /// The instant `n` seconds after the epoch: a history stamp that orders as `n` does.
    fn at(n: u32) -> Timestamp {
        Timestamp::from_unix_seconds(i64::from(n)).expect("a few seconds after the epoch")
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn texts(toasts: &Toasts) -> Vec<&str> {
        toasts.visible().iter().map(Toast::text).collect()
    }

    fn off() -> Display {
        Display { toasts_on: false }
    }

    #[test]
    fn info_and_success_expire_after_four_seconds() {
        for kind in [Info, Success] {
            let mut toasts = Toasts::default();
            toasts.raise(kind, "a", at(0));
            toasts.advance(secs(4) - TICK);
            assert_eq!(texts(&toasts), ["a"]);
            toasts.advance(TICK);
            assert!(toasts.visible().is_empty());
        }
    }

    #[test]
    fn warning_expires_after_eight_seconds() {
        let mut toasts = Toasts::default();
        toasts.raise(Warning, "a", at(0));
        toasts.advance(secs(8) - TICK);
        assert_eq!(texts(&toasts), ["a"]);
        toasts.advance(TICK);
        assert!(toasts.visible().is_empty());
    }

    #[test]
    fn error_is_sticky() {
        let mut toasts = Toasts::default();
        toasts.raise(Error, "a", at(0));
        toasts.advance(secs(3600));
        assert_eq!(texts(&toasts), ["a"]);
        assert_eq!(toasts.visible()[0].remaining(), None);
    }

    #[test]
    fn paused_toasts_do_not_run_down_and_resume_where_they_left_off() {
        let mut toasts = Toasts::default();
        toasts.raise(Info, "a", at(0));
        toasts.advance(secs(3));
        toasts.pause();
        assert!(toasts.is_paused());
        toasts.advance(secs(60));
        assert_eq!(texts(&toasts), ["a"]);
        toasts.resume();
        toasts.advance(secs(1));
        assert!(toasts.visible().is_empty());
    }

    #[test]
    fn a_duplicate_merges_counts_and_restarts_the_timer() {
        let mut toasts = Toasts::default();
        toasts.raise(Info, "a", at(0));
        toasts.advance(secs(3));
        toasts.raise(Info, "a", at(1));
        assert_eq!(toasts.visible().len(), 1);
        assert_eq!(toasts.visible()[0].count(), 2);
        toasts.advance(secs(3));
        assert_eq!(texts(&toasts), ["a"]);
        toasts.advance(secs(1));
        assert!(toasts.visible().is_empty());
    }

    #[test]
    fn a_merged_duplicate_becomes_the_newest() {
        let mut toasts = Toasts::default();
        toasts.raise(Info, "a", at(0));
        toasts.raise(Info, "b", at(1));
        toasts.raise(Info, "a", at(2));
        assert_eq!(texts(&toasts), ["b", "a"]);
    }

    #[test]
    fn same_text_of_a_different_kind_does_not_merge() {
        let mut toasts = Toasts::default();
        toasts.raise(Info, "a", at(0));
        toasts.raise(Warning, "a", at(1));
        assert_eq!(toasts.visible().len(), 2);
    }

    #[test]
    fn at_most_three_show_and_the_oldest_timed_is_evicted() {
        let mut toasts = Toasts::default();
        toasts.raise(Error, "e", at(0));
        toasts.raise(Info, "a", at(1));
        toasts.raise(Info, "b", at(2));
        toasts.raise(Info, "c", at(3));
        assert_eq!(texts(&toasts), ["e", "b", "c"]);
        assert_eq!(toasts.more_count(), 0);
    }

    #[test]
    fn a_sticky_error_is_held_back_only_when_every_visible_toast_is_sticky() {
        let mut toasts = Toasts::default();
        for (i, text) in ["e1", "e2", "e3"].into_iter().enumerate() {
            toasts.raise(Error, text, at(i as u32));
        }
        toasts.raise(Info, "a", at(3));
        assert_eq!(texts(&toasts), ["e2", "e3", "a"]);
        assert_eq!(toasts.more_count(), 1);

        // The held-back Error comes back into view once a slot frees.
        toasts.advance(secs(4));
        assert_eq!(texts(&toasts), ["e1", "e2", "e3"]);
        assert_eq!(toasts.more_count(), 0);
    }

    #[test]
    fn dismiss_newest_then_all() {
        let mut toasts = Toasts::default();
        toasts.raise(Error, "e", at(0));
        toasts.raise(Info, "a", at(1));
        assert!(toasts.dismiss_newest());
        assert_eq!(texts(&toasts), ["e"]);
        toasts.raise(Info, "b", at(2));
        toasts.dismiss_all();
        assert!(toasts.visible().is_empty());
        assert!(!toasts.dismiss_newest());
    }

    #[test]
    fn dismiss_visible_removes_that_toast_and_brings_a_held_back_error_into_view() {
        let mut toasts = Toasts::default();
        for i in 0..4 {
            toasts.raise(Error, format!("e{i}"), at(i));
        }
        assert_eq!(texts(&toasts), ["e1", "e2", "e3"]);
        assert!(toasts.dismiss_visible(1));
        assert_eq!(texts(&toasts), ["e0", "e1", "e3"]);
        assert_eq!(toasts.more_count(), 0);
        assert!(!toasts.dismiss_visible(3));
    }

    #[test]
    fn dismiss_all_includes_held_back_errors() {
        let mut toasts = Toasts::default();
        for i in 0..5 {
            toasts.raise(Error, format!("e{i}"), at(i));
        }
        assert_eq!(toasts.more_count(), 2);
        toasts.dismiss_all();
        assert_eq!(toasts.more_count(), 0);
        assert!(toasts.visible().is_empty());
    }

    #[test]
    fn with_toasts_off_non_errors_go_to_the_echo_for_their_lifetime() {
        let mut toasts = Toasts::new(off());
        toasts.raise(Success, "a", at(0));
        assert!(toasts.visible().is_empty());
        assert_eq!(toasts.echo().map(Toast::text), Some("a"));
        toasts.advance(secs(4));
        assert!(toasts.echo().is_none());
    }

    #[test]
    fn with_toasts_off_the_newest_non_error_replaces_the_echo() {
        let mut toasts = Toasts::new(off());
        toasts.raise(Info, "a", at(0));
        toasts.raise(Warning, "b", at(1));
        assert_eq!(toasts.echo().map(Toast::text), Some("b"));
    }

    #[test]
    fn with_toasts_off_an_echoed_duplicate_merges() {
        let mut toasts = Toasts::new(off());
        toasts.raise(Info, "a", at(0));
        toasts.raise(Info, "a", at(1));
        assert_eq!(toasts.echo().map(Toast::count), Some(2));
    }

    #[test]
    fn errors_always_toast() {
        let mut toasts = Toasts::new(off());
        toasts.raise(Error, "e", at(0));
        assert_eq!(texts(&toasts), ["e"]);
        assert!(toasts.echo().is_none());
    }

    #[test]
    fn with_toasts_on_nothing_echoes() {
        let mut toasts = Toasts::default();
        toasts.raise(Info, "a", at(0));
        assert!(toasts.echo().is_none());
    }

    #[test]
    fn turning_off_clears_non_errors_and_moves_the_newest_to_the_echo() {
        let mut toasts = Toasts::default();
        toasts.raise(Info, "a", at(0));
        toasts.raise(Error, "e", at(1));
        toasts.raise(Warning, "w", at(2));
        toasts.advance(secs(5));
        toasts.set_display(off());
        assert_eq!(texts(&toasts), ["e"]);
        let echo = toasts.echo().map(|t| (t.text(), t.remaining()));
        assert_eq!(echo, Some(("w", Some(secs(3)))));
    }

    #[test]
    fn turning_back_on_returns_the_echo_to_the_stack() {
        let mut toasts = Toasts::new(off());
        toasts.raise(Info, "a", at(0));
        toasts.set_display(Display::default());
        assert!(toasts.echo().is_none());
        assert_eq!(texts(&toasts), ["a"]);
    }

    fn test_text(kind: ToastKind) -> String {
        format!("{kind:?}")
    }

    fn kinds(toasts: &Toasts) -> Vec<(ToastKind, u32)> {
        toasts
            .visible()
            .iter()
            .map(|t| (t.kind(), t.count()))
            .collect()
    }

    #[test]
    fn the_test_raises_one_of_each_kind_a_second_apart() {
        let mut toasts = Toasts::default();
        toasts.raise_test(test_text, at(0));
        assert_eq!(kinds(&toasts), [(Success, 1)]);
        toasts.advance(secs(1) - TICK);
        assert_eq!(kinds(&toasts), [(Success, 1)]);
        toasts.advance(TICK);
        assert_eq!(kinds(&toasts), [(Success, 1), (Info, 1)]);
        toasts.advance(secs(1));
        assert_eq!(kinds(&toasts), [(Success, 1), (Info, 1), (Warning, 1)]);
        toasts.advance(secs(1));
        assert_eq!(kinds(&toasts), [(Info, 1), (Warning, 1), (Error, 1)]);
        assert_eq!(texts(&toasts), ["Info", "Warning", "Error"]);

        let history: Vec<_> = toasts.history().iter().map(|e| e.kind()).collect();
        assert_eq!(history, [Error, Warning, Info, Success]);
        assert!(toasts.is_ticking());
    }

    #[test]
    fn with_toasts_off_the_test_echoes_all_but_the_error_in_turn() {
        let mut toasts = Toasts::new(off());
        toasts.raise_test(test_text, at(0));
        let mut echoed = vec![toasts.echo().map(Toast::kind)];
        for _ in 0..3 {
            toasts.advance(secs(1));
            echoed.push(toasts.echo().map(Toast::kind));
        }
        assert_eq!(
            echoed,
            [Some(Success), Some(Info), Some(Warning), Some(Warning)]
        );
        assert_eq!(kinds(&toasts), [(Error, 1)]);
        assert_eq!(toasts.history().len(), 4);
    }

    #[test]
    fn a_second_test_merges_each_into_its_twin() {
        let mut toasts = Toasts::default();
        toasts.raise_test(test_text, at(0));
        toasts.raise_test(test_text, at(1));
        assert_eq!(kinds(&toasts), [(Success, 2)]);
        toasts.advance(secs(3));
        assert_eq!(kinds(&toasts), [(Info, 2), (Warning, 2), (Error, 2)]);
        let history: Vec<_> = toasts.history().iter().map(|e| e.count()).collect();
        assert_eq!(history, [2, 2, 2, 2]);
    }

    #[test]
    fn a_paused_test_waits() {
        let mut toasts = Toasts::default();
        toasts.raise_test(test_text, at(0));
        toasts.pause();
        toasts.advance(secs(5));
        assert_eq!(kinds(&toasts), [(Success, 1)]);
    }

    #[test]
    fn dismiss_all_drops_the_test_raises_still_waiting() {
        let mut toasts = Toasts::default();
        toasts.raise_test(test_text, at(0));
        toasts.dismiss_all();
        assert!(!toasts.is_ticking());
        toasts.advance(secs(5));
        assert!(toasts.visible().is_empty());
    }

    #[test]
    fn nothing_ticks_with_nothing_live_or_queued() {
        let mut toasts = Toasts::new(off());
        assert!(!toasts.is_ticking());
        toasts.raise(Info, "a", at(0));
        assert!(toasts.is_ticking(), "the echo runs down");
        toasts.advance(secs(4));
        assert!(!toasts.is_ticking());
    }

    #[test]
    fn every_toast_enters_the_history_whatever_the_preference() {
        let mut toasts = Toasts::new(off());
        toasts.raise(Info, "a", at(10));
        toasts.raise(Error, "e", at(20));
        let history: Vec<_> = toasts
            .history()
            .iter()
            .map(|e| (e.kind(), e.text(), e.last_raised()))
            .collect();
        assert_eq!(history, [(Error, "e", at(20)), (Info, "a", at(10))]);
    }

    #[test]
    fn a_merged_duplicate_is_one_history_entry_with_time_last_raised() {
        let mut toasts = Toasts::default();
        toasts.raise(Info, "a", at(10));
        toasts.raise(Info, "b", at(20));
        toasts.raise(Info, "a", at(30));
        let history: Vec<_> = toasts
            .history()
            .iter()
            .map(|e| (e.text(), e.count(), e.last_raised()))
            .collect();
        assert_eq!(history, [("a", 2, at(30)), ("b", 1, at(20))]);
    }

    #[test]
    fn an_expired_toast_raised_again_is_a_new_history_entry() {
        let mut toasts = Toasts::default();
        toasts.raise(Info, "a", at(10));
        toasts.advance(secs(4));
        toasts.raise(Info, "a", at(20));
        assert_eq!(toasts.history().len(), 2);
    }

    #[test]
    fn history_keeps_the_newest_hundred() {
        let mut toasts = Toasts::default();
        for i in 0..150 {
            toasts.raise(Info, format!("t{i}"), at(i));
            toasts.advance(secs(4));
        }
        let history = toasts.history();
        assert_eq!(history.len(), crate::HISTORY_LIMIT);
        assert_eq!(history.iter().next().map(|e| e.text()), Some("t149"));
        assert_eq!(history.iter().last().map(|e| e.text()), Some("t50"));
    }

    #[test]
    fn a_sticky_error_merging_after_its_entry_dropped_records_afresh() {
        let mut toasts = Toasts::default();
        toasts.raise(Error, "e", at(0));
        for i in 1..=100 {
            toasts.raise(Info, format!("t{i}"), at(i));
            toasts.advance(secs(4));
        }
        assert!(toasts.history().iter().all(|e| e.text() != "e"));
        toasts.raise(Error, "e", at(200));
        let newest = toasts
            .history()
            .iter()
            .next()
            .map(|e| (e.text(), e.count()));
        assert_eq!(newest, Some(("e", 2)));
    }
}
