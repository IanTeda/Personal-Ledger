-- Migration: create assistant_permissions table -- each Assistant Permission (GLOSSARY.md, ADR-0076):
-- what one Assistant, by name, may do with this Ledger. Ledger data that syncs with the Ledger, not
-- Configuration. A new Ledger has none, and an Assistant with none has every domain Off.
--
-- name is as first set, as the Permissions page shows it. name_key is the name trimmed and
-- case-folded by lib-assistant's name_key, in Rust, since SQLite's lower() folds ASCII only: it is
-- what every lookup matches, so " claude code " and "Ölbot" against "ölbot" find one row. approve
-- is Approve changes (ADR-0073). last_used is an ISO date, written outside History.

CREATE TABLE IF NOT EXISTS assistant_permissions (
    id UUID PRIMARY KEY,
    name TEXT NOT NULL,
    name_key TEXT NOT NULL UNIQUE,
    approve TEXT NOT NULL DEFAULT 'ask' CHECK (approve IN ('ask', 'auto')),
    last_used TEXT,
    created_on TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_on TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
);

CREATE TRIGGER IF NOT EXISTS trg_assistant_permissions_set_updated_on
AFTER UPDATE ON assistant_permissions
FOR EACH ROW
WHEN NEW.updated_on = OLD.updated_on
BEGIN
    UPDATE assistant_permissions
    SET updated_on = (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
    WHERE rowid = NEW.rowid;
END;
