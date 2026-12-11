-- Migration: create units table -- currencies, cryptocurrencies, stocks, precious metals,
-- and other tradeable instruments Accounts and Transactions are denominated in (FR.1-3,
-- CC-TUI-005). A Unit carries its quote Unit and an optional Price Source link (source, symbol)
-- (ADR-0043, ADR-0044, ADR-0078); its prices are Weekly Prices in unit_prices (ADR-0052). The
-- quote Unit is the base Unit unless a person picks another, and the base Unit quotes itself.
-- price_source and price_symbol are both null for a Unit with no Price Source, priced by hand, or
-- both set. price_source names the source, not a row: a built-in's fixed key (`coingecko`,
-- `yahoo-finance`, `frankfurter`) or a Custom source's name, so the link means the same source on
-- every device. It has no FK, and is never rewritten because a device lacks the source: the Unit
-- then reads Not on this device (ADR-0043's amendment "a Custom source is named, and a Unit keeps a
-- link to a source this device lacks").
-- precision is the decimal places its amounts and the prices quoted in it show at (GLOSSARY
-- Precision); the adapter always writes it, and the default is only for the legacy units module.

CREATE TABLE IF NOT EXISTS units (
    id UUID PRIMARY KEY,
    code TEXT UNIQUE NOT NULL,
    name TEXT NOT NULL,
    unit_kind TEXT NOT NULL CHECK (unit_kind IN
        ('currency', 'crypto', 'equity', 'fixed_income', 'commodity', 'custom')),
    precision INTEGER NOT NULL DEFAULT 2 CHECK (precision BETWEEN 0 AND 18),
    price_source TEXT,
    price_symbol TEXT,
    quote_unit_id UUID NOT NULL REFERENCES units(id),
    is_active BOOLEAN NOT NULL DEFAULT TRUE,
    created_on TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    updated_on TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    CHECK ((price_source IS NULL) = (price_symbol IS NULL))
);


-- Trigger to update updated_on on every unit row change
CREATE TRIGGER IF NOT EXISTS trg_units_set_updated_on
AFTER UPDATE ON units
FOR EACH ROW
WHEN NEW.updated_on = OLD.updated_on
BEGIN
    UPDATE units
    SET updated_on = (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
    WHERE rowid = NEW.rowid;
END;
