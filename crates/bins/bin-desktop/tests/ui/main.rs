//! The Desktop UI tests as one test binary (ADR-0030). Each View's test file is a module here,
//! so cargo links gpui once for the whole suite instead of once per file.

mod common;

#[expect(
    dead_code,
    reason = "the suite reads the reference's Command rows; commands_reference.rs reads its keys too"
)]
#[path = "../support/commands_doc.rs"]
mod commands_doc;

mod accounts_keyboard;
mod accounts_mouse;
mod bill_payments_pay_keyboard;
mod bill_payments_pay_mouse;
mod bills_keyboard;
mod bills_mouse;
mod budgets_keyboard;
mod budgets_mouse;
mod categories_keyboard;
mod categories_mouse;
mod dashboard_keyboard;
mod dashboard_mouse;
mod data_folder_keyboard;
mod data_folder_mouse;
mod documents_keyboard;
mod documents_mouse;
mod harness;
mod help_keyboard;
mod help_mouse;
mod import_keyboard;
mod import_mouse;
mod key_clashes;
mod ledger_file_keyboard;
mod ledger_file_mouse;
mod not_yet_built_keyboard;
mod not_yet_built_mouse;
mod palette_keyboard;
mod palette_mouse;
mod placeholders_keyboard;
mod placeholders_mouse;
mod quit_keyboard;
mod quit_mouse;
mod rebind_keyboard;
mod settings_about_keyboard;
mod settings_about_mouse;
mod settings_accounts_keyboard;
mod settings_accounts_mouse;
mod settings_backups_keyboard;
mod settings_backups_mouse;
mod settings_categories_keyboard;
mod settings_categories_mouse;
mod settings_display_keyboard;
mod settings_display_mouse;
mod settings_documents_keyboard;
mod settings_documents_mouse;
mod settings_general_keyboard;
mod settings_general_mouse;
mod settings_institutions_keyboard;
mod settings_institutions_mouse;
mod settings_inventory_keyboard;
mod settings_inventory_mouse;
mod settings_keyboard;
mod settings_ledger_keyboard;
mod settings_ledger_mouse;
mod settings_logs_keyboard;
mod settings_logs_mouse;
mod settings_mouse;
mod settings_payees_keyboard;
mod settings_payees_mouse;
mod settings_sync_server_keyboard;
mod settings_sync_server_mouse;
mod settings_tags_keyboard;
mod settings_tags_mouse;
mod settings_units_keyboard;
mod settings_units_mouse;
mod shell_keyboard;
mod shell_mouse;
mod smoke_accounts_persist;
mod smoke_bills_persist;
mod smoke_budgets_persist;
mod smoke_categories_persist;
mod smoke_documents_persist;
mod smoke_institutions_persist;
mod smoke_inventory_persist;
mod smoke_ledger_create_persist;
mod smoke_payees_persist;
mod smoke_tags_persist;
mod smoke_units_persist;
mod toasts_keyboard;
mod toasts_mouse;
mod transactions_keyboard;
mod transactions_mouse;
mod unit_prices_keyboard;
mod unit_prices_mouse;
