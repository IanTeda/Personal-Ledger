//! What the integration tests read back of each page and overlay: plain-value snapshot shapes and
//! the `Root` accessors that build them, one file per destination. Kept apart from the
//! `shell/<domain>_ui.rs` files so those mean only "this domain's behaviour wiring".

mod bills;
mod budgets;
mod documents;
mod keys;
mod overlays;
mod palette;
mod settings;
mod status;
mod transactions;

pub use crate::dashboard::DashboardBillSnapshot;
pub use crate::view::help::HelpGroup;
pub use bills::{BillRowSnapshot, BillsSnapshot};
pub use budgets::{BudgetRowSnapshot, BudgetsSnapshot};
pub use documents::DocumentsSnapshot;
pub use keys::{DisplayDatesSnapshot, PageKeysSnapshot};
pub use overlays::{ToastSnapshot, ToastsSnapshot};
pub use palette::{PaletteDrawnSnapshot, PaletteSnapshot};
pub use settings::{
    PageSnapshot, PriceSourcesFocused, SettingsAccountsSnapshot, SettingsAssistantsSnapshot,
    SettingsBackupsSnapshot, SettingsCategoriesSnapshot, SettingsDisplaySnapshot,
    SettingsDocumentTypesSnapshot, SettingsGeneralSnapshot, SettingsInstitutionsSnapshot,
    SettingsInventorySnapshot, SettingsLedgerSnapshot, SettingsLogsSnapshot,
    SettingsPayeesSnapshot, SettingsPermissionsSnapshot, SettingsPriceSourcesPageSnapshot,
    SettingsPriceSourcesSnapshot, SettingsSnapshot, SettingsTagsSnapshot, SettingsUnitsSnapshot,
    UnitPricesSnapshot,
};
pub use status::StatusSnapshot;
pub use transactions::{ChipSnapshot, ImportRowSnapshot, ImportSnapshot, TransactionsSnapshot};
