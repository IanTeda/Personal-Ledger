//! Settings › Backups's Presenter: the mockup's placeholder values and two stand-in buttons,
//! each of which only says on the status line, through [`Notify`](lib_toast::Notify), that it is
//! out of scope for this map. The Price Source API keys are the device's, in `personal-ledger.conf`
//! (#1855), so no backup holds one and this page shows none.

use std::convert::Infallible;

use lib_toast::Notice;
use lib_viper::keymap::{KeyBindingConfig, Keymap};
use lib_viper::presenter::{PagePresenter, Presenter};
use lib_viper::view::Hint;

use crate::keymap::{backups_keymap, settings_plain_page_legend};
use crate::msg;
use crate::protocols::BackupsRouter;

/// The mockup's own placeholder values, which the Backups index summary quotes too.
pub(crate) const PLACEHOLDER_LOCATION: &str = "~/.ledger/personal";
pub(crate) const PLACEHOLDER_LAST: &str = "12 sep 2026 \u{b7} 23:10";

/// What the person asks of Settings › Backups.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackupsEvent {
    BackupNow,
    ExportLedger,
    /// `e`: set up or edit Git backup. Not built, so the Presenter does nothing and each Client
    /// says so (ADR-0065's 2026-12-02 amendment).
    EditGit,
}

/// One label/value row, with the size its value is drawn at in pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupsRow {
    pub label: String,
    pub value: String,
    pub value_size: u8,
}

/// Settings › Backups as the Client draws it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupsViewModel {
    pub rows: Vec<BackupsRow>,
    pub backup_now: String,
    pub export_ledger: String,
    /// The page's keys, for the status line and the `?` cheat sheet: the frame's scroll and
    /// focus-index chords, which the Presenter reads from the frame's keymap under the config.
    pub hints: Vec<Hint>,
}

/// Settings › Backups's Presenter. It holds no state but its keys.
pub struct BackupsPresenter {
    keymap: Keymap<BackupsEvent>,
    legend: Vec<Hint>,
}

impl BackupsPresenter {
    pub fn new(config: &KeyBindingConfig) -> Self {
        let (keymap, legend) = Self::keys(config);
        Self { keymap, legend }
    }

    /// The page's keymap and its legend under `config`, as [`Self::new`] and
    /// [`PagePresenter::rebind`] build them.
    fn keys(config: &KeyBindingConfig) -> (Keymap<BackupsEvent>, Vec<Hint>) {
        (backups_keymap(config), settings_plain_page_legend(config))
    }
}

impl Presenter for BackupsPresenter {
    type Event = BackupsEvent;
    type ViewModel = BackupsViewModel;
    type Router<'r> = dyn BackupsRouter + 'r;

    fn handle(&mut self, event: BackupsEvent, router: &mut Self::Router<'_>) {
        let text = match event {
            BackupsEvent::BackupNow => msg::settings_status_backup_now_not_implemented(),
            BackupsEvent::ExportLedger => msg::settings_status_export_ledger_not_implemented(),
            // Not built: nothing to edit yet.
            BackupsEvent::EditGit => return,
        };
        router.notify(Notice::Status(text));
    }

    fn view_model(&self) -> BackupsViewModel {
        BackupsViewModel {
            rows: vec![
                BackupsRow {
                    label: msg::settings_backup_location(),
                    value: PLACEHOLDER_LOCATION.to_string(),
                    value_size: 11,
                },
                BackupsRow {
                    label: msg::settings_backup_last(),
                    value: PLACEHOLDER_LAST.to_string(),
                    value_size: 12,
                },
            ],
            backup_now: msg::settings_backup_now(),
            export_ledger: msg::settings_backup_export(),
            hints: self.legend.clone(),
        }
    }
}

impl PagePresenter for BackupsPresenter {
    /// The page opens no Dialog.
    type Outcome = Infallible;

    fn dialog_closed(_outcome: Option<Infallible>) -> Option<BackupsEvent> {
        None
    }

    fn keymap(&self) -> &Keymap<BackupsEvent> {
        &self.keymap
    }

    /// The keymap and the legend, which reads the frame's chords.
    fn rebind(&mut self, keys: &KeyBindingConfig) {
        (self.keymap, self.legend) = Self::keys(keys);
    }
}

#[cfg(test)]
mod tests {
    use lib_toast::Notify;

    use super::*;
    #[derive(Default)]
    struct Recording {
        notices: Vec<Notice>,
    }

    impl Notify for Recording {
        fn notify(&mut self, notice: Notice) {
            self.notices.push(notice);
        }
    }

    impl BackupsRouter for Recording {}

    fn presenter() -> BackupsPresenter {
        BackupsPresenter::new(&KeyBindingConfig::default())
    }

    #[test]
    fn each_stand_in_button_says_it_is_not_implemented() {
        let mut router = Recording::default();
        let mut presenter = presenter();

        presenter.handle(BackupsEvent::BackupNow, &mut router);
        presenter.handle(BackupsEvent::ExportLedger, &mut router);

        assert_eq!(
            router.notices,
            [
                Notice::Status("backup now — not implemented".to_string()),
                Notice::Status("export ledger — not implemented".to_string()),
            ]
        );
    }

    #[test]
    fn the_view_model_holds_the_placeholder_rows() {
        let model = presenter().view_model();

        assert_eq!(model.rows[0].value, "~/.ledger/personal");
        assert_eq!(model.export_ledger, "Export ledger (CSV)");
    }

    /// The drift test (#1630): every binding the keymap marks not yet built has no run here, so
    /// its event leaves the page as drawn and notifies nothing. It fails once a marked event is
    /// given a run, until its mark goes.
    #[test]
    fn every_binding_marked_not_yet_built_leaves_the_page_as_it_was() {
        let mut presenter = presenter();
        lib_viper::keymap::each_marked(crate::keymap::BACKUPS_BINDINGS, 1, |binding| {
            let view = presenter.view_model();
            let mut router = Recording::default();
            presenter.handle(binding.event, &mut router);
            assert!(router.notices.is_empty(), "{} notified", binding.command);
            assert_eq!(
                presenter.view_model(),
                view,
                "{} changed the page",
                binding.command
            );
        });
    }
}
