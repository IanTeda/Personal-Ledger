//! What the integration tests read back of the Settings pages, kept apart from `shell.rs` so the
//! snapshot shape and its accessor sit together.

#[doc(hidden)]
pub use crate::accounts::SettingsAccountsSnapshot;
#[doc(hidden)]
pub use crate::assistant::SettingsAssistantsSnapshot;
#[doc(hidden)]
pub use crate::assistant::SettingsPermissionsSnapshot;
#[doc(hidden)]
pub use crate::document_types::SettingsDocumentTypesSnapshot;
#[doc(hidden)]
pub use crate::institutions::SettingsInstitutionsSnapshot;
#[doc(hidden)]
pub use crate::inventory::SettingsInventorySnapshot;
#[doc(hidden)]
pub use crate::payees::SettingsPayeesSnapshot;
#[doc(hidden)]
pub use crate::price_sources::SettingsPriceSourcesPageSnapshot;
#[doc(hidden)]
pub use crate::settings::backups::SettingsBackupsSnapshot;
#[doc(hidden)]
pub use crate::settings::general::SettingsGeneralSnapshot;
#[doc(hidden)]
pub use crate::settings::ledger::SettingsLedgerSnapshot;
#[doc(hidden)]
pub use crate::settings::logs::SettingsLogsSnapshot;
#[doc(hidden)]
pub use crate::settings::snapshot::{PageSnapshot, SettingsDisplaySnapshot, SettingsSnapshot};
use crate::shell::router::Root;
#[doc(hidden)]
pub use crate::tags::SettingsTagsSnapshot;
#[doc(hidden)]
pub use crate::units::{
    PriceSourcesFocused, SettingsPriceSourcesSnapshot, SettingsUnitsSnapshot, UnitPricesSnapshot,
};

pub use crate::categories::SettingsCategoriesSnapshot;

impl Root {
    /// The Settings shell for a test: the page on show, as the View builds it, and the open
    /// dialog.
    #[doc(hidden)]
    pub fn settings_snapshot(&self, cx: &gpui::App) -> SettingsSnapshot {
        SettingsSnapshot {
            status_message: self.status_message(),
            ..self.settings.read(cx).snapshot(cx)
        }
    }

    /// A Settings page's snapshot for a test, read from the page `S` names, as the View builds it.
    #[doc(hidden)]
    pub fn settings_page_snapshot<S: PageSnapshot>(&self, cx: &gpui::App) -> S {
        S::read(self.settings.read(cx).page::<S::Presenter>(cx).read(cx), cx)
    }
}
