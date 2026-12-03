//! Settings › Sync server's Presenter: a read-only column of the mockup's placeholder values and a
//! "Sync now" stand-in. Sync now is permanently out of scope for this map, so its event only says
//! so on the status line, through [`Notify`].

use std::convert::Infallible;

use lib_toast::{Notice, Notify};
use lib_viper::keymap::{KeyBindingConfig, Keymap};
use lib_viper::presenter::{PagePresenter, Presenter};
use lib_viper::view::Hint;

use crate::keymap::{settings_plain_page_legend, sync_server_keymap};
use crate::msg;

/// The mockup's own placeholder values, which the Sync server index summary quotes too.
pub(crate) const PLACEHOLDER_URL: &str = "sync.ledger.localhost";
pub(crate) const PLACEHOLDER_LAST: &str = "14 sep 2026 \u{b7} 09:14";

/// What the person asks of Settings › Sync server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncServerEvent {
    /// The "Sync now" button, or `s`.
    SyncNow,
    /// `e`: edit the server's address and access token. Not built, so the Presenter does nothing
    /// and each Client says so (ADR-0065's 2026-12-02 amendment).
    Edit,
}

/// Settings › Sync server as the Client draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncServerViewModel {
    pub url_label: String,
    pub url: String,
    pub status_label: String,
    pub connected: String,
    pub last_label: String,
    pub last: String,
    pub sync_now: String,
    /// The page's keys, for the status line and the `?` cheat sheet: the frame's scroll and
    /// focus-index chords, which the Presenter reads from the frame's keymap under the config.
    pub hints: Vec<Hint>,
}

/// Settings › Sync server's Presenter. It holds no state: its events are its button's click and
/// the keys that sync and edit.
#[derive(Debug)]
pub struct SyncServerPresenter {
    keymap: Keymap<SyncServerEvent>,
    legend: Vec<Hint>,
}

impl SyncServerPresenter {
    pub fn new(config: &KeyBindingConfig) -> Self {
        Self {
            keymap: sync_server_keymap(config),
            legend: settings_plain_page_legend(config),
        }
    }
}

impl Presenter for SyncServerPresenter {
    type Event = SyncServerEvent;
    type ViewModel = SyncServerViewModel;
    type Router<'r> = dyn Notify + 'r;

    fn handle(&mut self, event: SyncServerEvent, router: &mut Self::Router<'_>) {
        match event {
            SyncServerEvent::SyncNow => router.notify(Notice::Status(
                msg::settings_status_sync_now_not_implemented(),
            )),
            // Not built: nothing to edit yet.
            SyncServerEvent::Edit => {}
        }
    }

    fn view_model(&self) -> SyncServerViewModel {
        SyncServerViewModel {
            url_label: msg::settings_sync_url(),
            url: PLACEHOLDER_URL.to_string(),
            status_label: msg::settings_sync_status(),
            connected: msg::settings_sync_connected(),
            last_label: msg::settings_sync_last(),
            last: PLACEHOLDER_LAST.to_string(),
            sync_now: msg::settings_sync_now(),
            hints: self.legend.clone(),
        }
    }
}

impl PagePresenter for SyncServerPresenter {
    /// Sync server opens no Dialog.
    type Outcome = Infallible;

    /// Sync server opens no Dialog, so there is nothing to tell it.
    fn dialog_closed(_outcome: Option<Infallible>) -> Option<SyncServerEvent> {
        None
    }

    fn keymap(&self) -> &Keymap<SyncServerEvent> {
        &self.keymap
    }

    /// The keymap, and the legend, which reads the frame's chords.
    fn rebind(&mut self, keys: &KeyBindingConfig) {
        self.keymap = sync_server_keymap(keys);
        self.legend = settings_plain_page_legend(keys);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_now_says_it_is_not_implemented() {
        let mut notices: Vec<Notice> = Vec::new();

        SyncServerPresenter::new(&KeyBindingConfig::default())
            .handle(SyncServerEvent::SyncNow, &mut notices);

        assert_eq!(
            notices,
            [Notice::Status("sync now — not implemented".to_string())]
        );
    }

    #[test]
    fn edit_is_not_built_and_does_nothing() {
        let mut notices: Vec<Notice> = Vec::new();

        SyncServerPresenter::new(&KeyBindingConfig::default())
            .handle(SyncServerEvent::Edit, &mut notices);

        assert!(notices.is_empty());
    }

    #[test]
    fn the_view_model_holds_the_placeholder_values() {
        let model = SyncServerPresenter::new(&KeyBindingConfig::default()).view_model();

        assert_eq!(model.url, "sync.ledger.localhost");
        assert_eq!(model.sync_now, "Sync now");
        assert_eq!(model.connected, "connected");
    }

    /// The drift test (#1630): every binding the keymap marks not yet built has no run here, so
    /// its event leaves the page as drawn and notifies nothing. It fails once a marked event is
    /// given a run, until its mark goes.
    #[test]
    fn every_binding_marked_not_yet_built_leaves_the_page_as_it_was() {
        let mut presenter = SyncServerPresenter::new(&KeyBindingConfig::default());
        let marked: Vec<_> = crate::keymap::SYNC_SERVER_BINDINGS
            .iter()
            .filter(|binding| binding.not_yet_built)
            .collect();
        assert_eq!(marked.len(), 1, "the marked bindings");
        for binding in marked {
            let view = presenter.view_model();
            let mut notices: Vec<Notice> = Vec::new();
            presenter.handle(binding.event, &mut notices);
            assert!(notices.is_empty(), "{} notified", binding.command);
            assert_eq!(
                presenter.view_model(),
                view,
                "{} changed the page",
                binding.command
            );
        }
    }
}
