//! The Settings module's Presenters: the frame's, and each config page's as it moves here
//! (General and Display, #1039).

mod about;
pub(crate) mod backups;
mod clear_logs;
mod device;
pub mod display;
mod form;
mod frame;
pub mod general;
pub mod ledger;
pub mod logs;
mod remove_api_keys;
pub(crate) mod sync_server;

pub use about::{AboutEvent, AboutPresenter, AboutSetup, AboutViewModel};
pub use backups::{BackupsEvent, BackupsPresenter, BackupsRow, BackupsSetup, BackupsViewModel};
pub use clear_logs::{ClearLogsEvent, ClearLogsOutcome, ClearLogsPresenter, ClearLogsViewModel};
pub use device::device_status;
pub use display::{
    ColourCardView, ColourThemeView, DisplayEvent, DisplayField, DisplayOutput, DisplayPresenter,
    DisplaySettings, DisplaySetup, DisplayViewModel, PreviewRowView, PreviewView,
};
pub use form::{FieldValue, FieldView, FieldViews, Presentation};
pub use frame::{
    Breadcrumb, IndexGroup, IndexRow, PickerGroup, PickerRow, PickerView, SettingsFocus,
    SettingsFrameEvent, SettingsFramePresenter, SettingsFrameSetup, SettingsFrameViewModel,
};
pub use general::{
    DataFolderOutcome, DataFolderView, GeneralEvent, GeneralField, GeneralPresenter,
    GeneralSettings, GeneralSetup, GeneralViewModel, LocaleLine, ThisDeviceView,
};
pub use ledger::{
    BaseUnitView, FinancialYearView, LedgerEvent, LedgerField, LedgerPresenter, LedgerSetup,
    LedgerTextView, LedgerViewModel,
};
pub use logs::{
    LogChange, LogListChange, LogRow, LogScroll, LogsEvent, LogsPresenter, LogsSetup, LogsViewModel,
};
pub use remove_api_keys::{
    RemoveApiKeysEvent, RemoveApiKeysOutcome, RemoveApiKeysPresenter, RemoveApiKeysViewModel,
};
pub use sync_server::{SyncServerEvent, SyncServerPresenter, SyncServerViewModel};
