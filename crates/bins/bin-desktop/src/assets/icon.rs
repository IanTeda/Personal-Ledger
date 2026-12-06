//! Bundled Lucide icon names, from `docs/ux/desktop-mockups/01-shell/README.md`'s "Assets"
//! table -- resolved through `crate::assets::Assets`, the app's own `gpui::AssetSource`
//! (`gpui-component`'s `Icon` ships no SVGs of its own).

use gpui_component::Icon;

use crate::navigation::nav::Noun;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopIcon {
    Dashboard,
    Transactions,
    Accounts,
    Categories,
    Payees,
    Tags,
    Documents,
    Notifications,
    Cash,
    Inventory,
    Loans,
    CreditCards,
    Investments,
    Bills,
    Budgets,
    Reports,
    Settings,
    RailToggle,
    Palette,
    AddTransaction,
    Flagged,
    /// TopBar window controls (issue #162) -- minimize-to-taskbar.
    WindowMinimize,
    /// TopBar window controls (issue #162) -- maximize/restore toggle.
    WindowMaximize,
    /// TopBar window controls (issue #162) -- quits the app.
    WindowClose,
    /// The top bar's Back, before the wordmark.
    NavBack,
    /// The top bar's Forward, beside Back.
    NavForward,
    /// The top bar's Undo, after the wordmark.
    Undo,
    /// The caret opening the top bar's recent-actions list beside Undo.
    UndoMenu,
    /// A closed select's caret, a filter chip's and a number field's down arrow.
    ChevronDown,
    /// An open select's caret and a number field's up arrow.
    ChevronUp,
    /// The "1e" file explorer's row icon for a folder (issue #165).
    Folder,
    /// The "1e" file explorer's row icon for any non-folder entry, openable or not.
    File,
    /// The Settings pages with no rail noun of their own, on the Medium index page's rows
    /// (DESKTOP-119).
    SettingsGeneral,
    SettingsDisplay,
    /// The Ledger page, which acts on the Ledger file, so it shares the explorer's file.
    SettingsLedger,
    SettingsUnits,
    SettingsSyncServer,
    SettingsBackups,
    SettingsLogs,
    SettingsAbout,
    /// The API key box's eye while the key is hidden, and while shown.
    ShowSecret,
    HideSecret,
}

impl DesktopIcon {
    fn path(self) -> &'static str {
        match self {
            Self::Dashboard => "icons/layout-dashboard.svg",
            Self::Transactions => "icons/align-justify.svg",
            Self::Accounts => "icons/wallet.svg",
            Self::Categories => "icons/tag.svg",
            Self::Payees => "icons/circle-user.svg",
            Self::Tags => "icons/tags.svg",
            Self::Documents => "icons/files.svg",
            Self::Notifications => "icons/bell.svg",
            Self::Cash => "icons/banknote.svg",
            Self::Inventory => "icons/package.svg",
            Self::Loans => "icons/landmark.svg",
            Self::CreditCards => "icons/credit-card.svg",
            Self::Investments => "icons/chart-candlestick.svg",
            Self::Bills => "icons/receipt.svg",
            Self::Budgets => "icons/gauge.svg",
            Self::Reports => "icons/trending-up.svg",
            Self::Settings => "icons/settings.svg",
            Self::RailToggle => "icons/panel-left.svg",
            Self::Palette => "icons/search.svg",
            Self::AddTransaction => "icons/plus.svg",
            Self::Flagged => "icons/flag.svg",
            Self::WindowMinimize => "icons/minus.svg",
            Self::WindowMaximize => "icons/square.svg",
            Self::WindowClose => "icons/x.svg",
            Self::NavBack => "icons/chevron-left.svg",
            Self::NavForward => "icons/chevron-right.svg",
            Self::Undo => "icons/undo-2.svg",
            Self::UndoMenu | Self::ChevronDown => "icons/chevron-down.svg",
            Self::ChevronUp => "icons/chevron-up.svg",
            Self::Folder => "icons/folder.svg",
            Self::File => "icons/file.svg",
            Self::SettingsGeneral => "icons/sliders-horizontal.svg",
            Self::SettingsDisplay => "icons/monitor.svg",
            Self::SettingsLedger => "icons/file.svg",
            Self::SettingsUnits => "icons/circle-dollar-sign.svg",
            Self::SettingsSyncServer => "icons/refresh-cw.svg",
            Self::SettingsBackups => "icons/database.svg",
            Self::SettingsLogs => "icons/square-terminal.svg",
            Self::SettingsAbout => "icons/info.svg",
            Self::ShowSecret => "icons/eye.svg",
            Self::HideSecret => "icons/eye-off.svg",
        }
    }

    /// A `gpui_component::Icon` ready to size/color and render, e.g.
    /// `icon.icon().text_color(color::foreground(cx)).with_size(px(14.0))`.
    pub fn icon(self) -> Icon {
        Icon::empty().path(self.path())
    }
}

/// The primary rail's own icon for each noun. `Tags` uses the plural Lucide `tags` glyph,
/// distinct from `Categories`' singular `tag` (already bundled and reused there) -- the two
/// read as siblings without being visually identical.
impl From<Noun> for DesktopIcon {
    fn from(noun: Noun) -> Self {
        match noun {
            Noun::Dashboard => DesktopIcon::Dashboard,
            Noun::Transactions => DesktopIcon::Transactions,
            Noun::Documents => DesktopIcon::Documents,
            Noun::Notifications => DesktopIcon::Notifications,
            Noun::Cash => DesktopIcon::Cash,
            Noun::Inventory => DesktopIcon::Inventory,
            Noun::Loans => DesktopIcon::Loans,
            Noun::CreditCards => DesktopIcon::CreditCards,
            Noun::Investments => DesktopIcon::Investments,
            Noun::Bills => DesktopIcon::Bills,
            Noun::Budgets => DesktopIcon::Budgets,
            Noun::Reports => DesktopIcon::Reports,
            Noun::Settings => DesktopIcon::Settings,
            Noun::Accounts => DesktopIcon::Accounts,
            Noun::Categories => DesktopIcon::Categories,
            Noun::Tags => DesktopIcon::Tags,
            Noun::Payees => DesktopIcon::Payees,
            // A Balance Check belongs to an Account, and the screen is off the rail until built.
            Noun::BalanceChecks => DesktopIcon::Accounts,
        }
    }
}
