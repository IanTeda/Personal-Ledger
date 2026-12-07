//! The Units adapter: `lib-units`' Units, Price Sources and base Unit ports over the `units`,
//! `unit_prices`, `price_sources` and `ledger` tables, and `lib-transactions`' `TransactionUnits`
//! read port from the same rows (ADR-0046, #925).
//!
//! It loads every row into memory, blocking, and serves reads from there. A port write changes
//! memory at once and joins the [`PendingWrites`] every adapter shares, which the bin commits
//! after each Interactor call, so one call is one transaction whatever domains it writes.
//!
//! A built-in Price Source has a row only once a person overrides it, and Manual entry never has
//! one (ADR-0043), so `units.price_source_id` is not a foreign key.

use std::collections::HashMap;

use lib_core::{Money, PriceSourceId, TimeOfDay, Timestamp, UnitId, UnitKind, UnitRef};
use lib_units::{
    BaseUnitRepository, BuiltInOverride, CustomSource, Endpoint, HistoryEndpoint, HistoryRef,
    KeyPlacement, PortsMut, Precision, PriceLink, PriceSourceAuth, PriceSourceRecord,
    PriceSourceRepository, RequestHeader, SeriesShape, UnitRepository, UnitRow, UnitUsage, Updates,
    WeeklyPrice,
};
use sqlx::SqliteConnection;

use crate::commit::PendingWrites;
use crate::writer::{BoxFuture, Change, Domain, Writer};
use crate::{Error, Result};

/// One port write, saved in the order it was made.
#[derive(Debug, Clone)]
enum UnitsChange {
    UpsertUnit(UnitRow),
    DeleteUnit(UnitId),
    UpsertPriceSource(PriceSourceRecord),
    DeletePriceSource(PriceSourceId),
    SetBaseUnit(UnitId),
}

/// The Units domain, held in memory and saved through the shared writer.
pub struct UnitsAdapter {
    units: StoredUnits,
    price_sources: StoredPriceSources,
    base_unit: StoredBaseUnit,
    pending: PendingWrites,
}

impl UnitsAdapter {
    /// Loads every Unit, Price Source row and the base Unit through `pending`'s writer, blocking
    /// until they are read. The adapter's writes join `pending`.
    ///
    /// # Errors
    /// Returns [`Error::NotFound`] if the database has no base Unit yet, as an empty one doesn't:
    /// [`Self::seed`] it first. Otherwise the error of the read.
    #[tracing::instrument(name = "Load the Units", level = "debug", skip_all, err)]
    pub fn load(pending: PendingWrites) -> Result<Self> {
        let rows = pending.writer().run(|pool| async move {
            let mut conn = pool.acquire().await?;
            read(&mut conn).await
        })?;
        Ok(Self {
            units: StoredUnits {
                rows: rows.units,
                pending: pending.clone(),
            },
            price_sources: StoredPriceSources {
                rows: rows.records,
                pending: pending.clone(),
            },
            base_unit: StoredBaseUnit {
                id: rows.base_unit,
                pending: pending.clone(),
            },
            pending,
        })
    }

    /// Writes `units`, `records` and `base_unit` in one transaction, blocking until it lands. For
    /// an empty database, before the first [`Self::load`]: a file with no `ledger` row is given one
    /// on `base_unit` with the Sample Ledger's Preferences, since the row holds both. A Ledger
    /// that already has its row keeps it, so seeding again never resets the person's choice.
    ///
    /// [`Self::seed`] with the rows of an in-memory set, the sample's or a test's.
    ///
    /// # Errors
    /// Returns the error of the write; nothing is written then.
    pub fn seed_from(writer: &Writer, ports: lib_units::fake::InMemoryPorts) -> Result<()> {
        Self::seed(
            writer,
            ports.units.units,
            ports.price_sources.records,
            ports.base_unit.0,
        )
    }

    /// # Errors
    /// Returns the error of the write; nothing is written then.
    #[tracing::instrument(name = "Seed the Units", level = "debug", skip_all, err)]
    pub fn seed(
        writer: &Writer,
        units: Vec<UnitRow>,
        records: Vec<PriceSourceRecord>,
        base_unit: UnitId,
    ) -> Result<()> {
        writer.run(move |pool| async move {
            let mut transaction = pool.begin().await?;
            Self::seed_in(&mut transaction, &units, &records).await?;
            crate::adapter::ledger::seed_in(
                &mut transaction,
                &crate::seed::sample_ledger_row(),
                base_unit,
            )
            .await?;
            transaction.commit().await?;
            Ok(())
        })
    }

    /// [`Self::seed`]'s Units and Price Sources on `conn`, so a seed of several domains commits
    /// them in one transaction (#886). It defers `conn`'s foreign keys to the commit. The base
    /// Unit is on the `ledger` row, which the caller writes whole (`adapter::ledger`).
    ///
    /// # Errors
    /// Returns the error of a write.
    pub(crate) async fn seed_in(
        conn: &mut SqliteConnection,
        units: &[UnitRow],
        records: &[PriceSourceRecord],
    ) -> Result<()> {
        // A seed's Units may quote one listed after them.
        sqlx::query("PRAGMA defer_foreign_keys = ON")
            .execute(&mut *conn)
            .await?;
        for unit in units {
            upsert_unit(conn, unit).await?;
        }
        for record in records {
            upsert_price_source(conn, record).await?;
        }
        Ok(())
    }

    /// Drops the Units changes not yet committed and loads the rows again, blocking. For after a
    /// [`WriteFailure`](crate::writer::WriteFailure) names [`Domain::Units`], so memory matches
    /// the file again.
    ///
    /// # Errors
    /// Returns the error of the read; memory is left as it was then.
    #[tracing::instrument(name = "Reload the Units", level = "debug", skip_all, err)]
    pub fn reload(&mut self) -> Result<()> {
        let fresh = Self::load(self.pending.clone())?;
        self.units.rows = fresh.units.rows;
        self.price_sources.rows = fresh.price_sources.rows;
        self.base_unit.id = fresh.base_unit.id;
        self.pending.discard(Domain::Units);
        Ok(())
    }

    pub fn units(&self) -> &dyn UnitRepository {
        &self.units
    }

    pub fn price_sources(&self) -> &dyn PriceSourceRepository {
        &self.price_sources
    }

    pub fn base_unit(&self) -> &dyn BaseUnitRepository {
        &self.base_unit
    }

    /// The three ports, with `usage` from the domains that name Units, for one Interactor call.
    pub fn split_mut<'a>(&'a mut self, usage: &'a dyn UnitUsage) -> PortsMut<'a> {
        PortsMut {
            units: &mut self.units,
            price_sources: &mut self.price_sources,
            base_unit: &mut self.base_unit,
            usage,
        }
    }
}

struct StoredUnits {
    rows: Vec<UnitRow>,
    pending: PendingWrites,
}

impl UnitRepository for StoredUnits {
    fn units(&self) -> Vec<UnitRow> {
        self.rows.clone()
    }

    fn unit_count(&self) -> usize {
        self.rows.len()
    }

    fn unit(&self, id: UnitId) -> Option<UnitRow> {
        self.rows.iter().find(|unit| unit.id == id).cloned()
    }

    /// A stored Unit keeps its own `created_on`. A new one keeps the day its caller stamped it
    /// with (`AddUnit` stamps it from its caller's Clock); one with none is stamped by the column's
    /// default as it is written, and reads that day back on the next load.
    fn upsert_unit(&mut self, mut unit: UnitRow) {
        match self.rows.iter_mut().find(|row| row.id == unit.id) {
            Some(row) => {
                unit.created_on = unit.created_on.or(row.created_on);
                *row = unit.clone();
            }
            None => self.rows.push(unit.clone()),
        }
        self.pending.push(UnitsChange::UpsertUnit(unit));
    }

    fn delete_unit(&mut self, id: UnitId) {
        self.rows.retain(|row| row.id != id);
        self.pending.push(UnitsChange::DeleteUnit(id));
    }
}

struct StoredPriceSources {
    rows: Vec<PriceSourceRecord>,
    pending: PendingWrites,
}

impl PriceSourceRepository for StoredPriceSources {
    fn price_source_records(&self) -> Vec<PriceSourceRecord> {
        self.rows.clone()
    }

    fn upsert_price_source(&mut self, record: PriceSourceRecord) {
        match self.rows.iter_mut().find(|row| row.id() == record.id()) {
            Some(row) => *row = record.clone(),
            None => self.rows.push(record.clone()),
        }
        self.pending.push(UnitsChange::UpsertPriceSource(record));
    }

    fn delete_price_source(&mut self, id: PriceSourceId) {
        self.rows.retain(|row| row.id() != id);
        self.pending.push(UnitsChange::DeletePriceSource(id));
    }
}

struct StoredBaseUnit {
    id: UnitId,
    pending: PendingWrites,
}

impl BaseUnitRepository for StoredBaseUnit {
    fn base_unit(&self) -> UnitId {
        self.id
    }

    fn set_base_unit(&mut self, id: UnitId) {
        self.id = id;
        self.pending.push(UnitsChange::SetBaseUnit(id));
    }
}

impl Change for UnitsChange {
    fn domain(&self) -> Domain {
        Domain::Units
    }

    fn apply<'c>(self: Box<Self>, conn: &'c mut SqliteConnection) -> BoxFuture<'c, Result<()>> {
        Box::pin(async move { save(conn, &self).await })
    }
}

async fn save(conn: &mut SqliteConnection, change: &UnitsChange) -> Result<()> {
    match change {
        UnitsChange::UpsertUnit(unit) => upsert_unit(conn, unit).await,
        UnitsChange::DeleteUnit(id) => {
            sqlx::query!("DELETE FROM units WHERE id = ?", id)
                .execute(conn)
                .await?;
            Ok(())
        }
        UnitsChange::UpsertPriceSource(record) => upsert_price_source(conn, record).await,
        UnitsChange::DeletePriceSource(id) => {
            sqlx::query!("DELETE FROM price_sources WHERE id = ?", id)
                .execute(conn)
                .await?;
            Ok(())
        }
        // The row is written whole as the Ledger is created, so a base Unit change only updates
        // its own column and leaves the Ledger adapter's alone.
        UnitsChange::SetBaseUnit(id) => {
            sqlx::query!("UPDATE ledger SET base_unit_id = ? WHERE id = 1", id)
                .execute(conn)
                .await?;
            Ok(())
        }
    }
}

/// Writes the Unit and its Weekly Prices, which are written afresh: a quote change clears them all
/// and a price rewrites the current week, so the row's whole list is what lands. `created_on` is
/// written only as the row is inserted, the column's default when the Unit has none yet, and never
/// changes after.
async fn upsert_unit(conn: &mut SqliteConnection, unit: &UnitRow) -> Result<()> {
    let precision = unit.precision.get();
    let created_on = unit
        .created_on
        .map(|day| Timestamp::at(day, TimeOfDay::MIDNIGHT));
    sqlx::query!(
        "INSERT INTO units (id, code, name, unit_kind, precision, price_source_id, price_symbol,
                            quote_unit_id, is_active, created_on)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?,
                 COALESCE(?, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')))
         ON CONFLICT (id) DO UPDATE SET
             code = excluded.code,
             name = excluded.name,
             unit_kind = excluded.unit_kind,
             precision = excluded.precision,
             price_source_id = excluded.price_source_id,
             price_symbol = excluded.price_symbol,
             quote_unit_id = excluded.quote_unit_id,
             is_active = excluded.is_active",
        unit.id,
        unit.code,
        unit.name,
        unit.kind,
        precision,
        unit.link.source_id,
        unit.link.symbol,
        unit.link.quote,
        unit.is_active,
        created_on,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!("DELETE FROM unit_prices WHERE unit_id = ?", unit.id)
        .execute(&mut *conn)
        .await?;
    for price in &unit.prices {
        sqlx::query!(
            "INSERT INTO unit_prices (unit_id, week, close, open, high, low, written_on)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
            unit.id,
            price.week,
            price.close,
            price.open,
            price.high,
            price.low,
            price.written_at,
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// A Price Source row's columns. A built-in's endpoint is code, so only a Custom source fills
/// the endpoint columns.
struct SourceColumns<'a> {
    id: PriceSourceId,
    origin: &'static str,
    name: &'a str,
    updates: &'static str,
    endpoint: Option<&'a Endpoint>,
}

async fn upsert_price_source(
    conn: &mut SqliteConnection,
    record: &PriceSourceRecord,
) -> Result<()> {
    let row = match record {
        PriceSourceRecord::BuiltIn(source) => SourceColumns {
            id: source.id,
            origin: BUILT_IN,
            name: &source.name,
            updates: updates_str(source.updates),
            endpoint: None,
        },
        PriceSourceRecord::Custom(source) => SourceColumns {
            id: source.id,
            origin: CUSTOM,
            name: &source.name,
            updates: updates_str(source.updates),
            endpoint: Some(&source.endpoint),
        },
    };
    let (key_placement, key_name) = match row.endpoint.map(|endpoint| &endpoint.auth) {
        Some(PriceSourceAuth::ApiKey {
            placement, name, ..
        }) => (Some(placement_str(*placement)), Some(name.as_ref())),
        Some(PriceSourceAuth::None) | None => (None, None),
    };
    let address = row.endpoint.map(|endpoint| endpoint.address.as_ref());
    let request = row.endpoint.map(|endpoint| endpoint.request.as_ref());
    let price_path = row.endpoint.map(|endpoint| endpoint.price_path.as_ref());
    let headers = row
        .endpoint
        .and_then(|endpoint| headers_column(&endpoint.headers));
    let history = row
        .endpoint
        .and_then(|endpoint| endpoint.history.as_deref());
    let history_request = history.map(|history| history.request.as_ref());
    let history_series_path = history.map(|history| history.series_path.as_ref());
    let history_date_path = history.map(|history| history.date_path.as_ref());
    let history_price_path = history.map(|history| history.price_path.as_ref());
    let history_shape = history
        .map(|history| shape_str(&history.shape))
        .transpose()?;
    sqlx::query!(
        "INSERT INTO price_sources (id, origin, name, updates, address, request, price_path,
                                    key_placement, key_name, headers, history_request,
                                    history_series_path, history_date_path, history_price_path,
                                    history_shape)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET
             origin = excluded.origin,
             name = excluded.name,
             updates = excluded.updates,
             address = excluded.address,
             request = excluded.request,
             price_path = excluded.price_path,
             key_placement = excluded.key_placement,
             key_name = excluded.key_name,
             headers = excluded.headers,
             history_request = excluded.history_request,
             history_series_path = excluded.history_series_path,
             history_date_path = excluded.history_date_path,
             history_price_path = excluded.history_price_path,
             history_shape = excluded.history_shape",
        row.id,
        row.origin,
        row.name,
        row.updates,
        address,
        request,
        price_path,
        key_placement,
        key_name,
        headers,
        history_request,
        history_series_path,
        history_date_path,
        history_price_path,
        history_shape,
    )
    .execute(conn)
    .await?;
    Ok(())
}

/// `headers` as the `headers` column holds them, one `Name: value` per line, or `None` for none.
fn headers_column(headers: &[RequestHeader]) -> Option<String> {
    (!headers.is_empty()).then(|| {
        headers
            .iter()
            .map(|header| format!("{}: {}", header.name, header.value))
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// The `headers` column of source `id` read back; a line with no `:` refuses only a file edited by
/// hand.
fn parse_headers(id: PriceSourceId, column: Option<&str>) -> Result<Vec<RequestHeader>> {
    column
        .unwrap_or_default()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (name, value) = line.split_once(':').ok_or_else(|| {
                Error::UnitsBuilder(format!("price source {id} has a header with no name"))
            })?;
            Ok(RequestHeader {
                name: name.trim().to_string().into(),
                value: value.trim().to_string().into(),
            })
        })
        .collect()
}

/// How the `history_shape` column names a series' shape. Only a built-in, which is never stored,
/// has columns, so a Custom source holding one refuses as a bug.
fn shape_str(shape: &SeriesShape) -> Result<&'static str> {
    match shape {
        SeriesShape::Points => Ok("points"),
        SeriesShape::Keyed => Ok("keyed"),
        SeriesShape::Columns { .. } => Err(Error::Validation(
            "only a built-in's history has columns".into(),
        )),
    }
}

/// Custom source `id`'s history request read back from its columns, `None` when it has none. The
/// table's CHECKs keep them whole, so a missing one or an unknown shape refuses only a file
/// edited by hand.
fn history_endpoint(
    id: PriceSourceId,
    request: Option<String>,
    series_path: Option<String>,
    date_path: Option<String>,
    price_path: Option<String>,
    shape: Option<&str>,
) -> Result<Option<HistoryEndpoint>> {
    let Some(request) = request else {
        return Ok(None);
    };
    let broken = || Error::UnitsBuilder(format!("price source {id} has a broken history request"));
    let shape = match shape {
        Some("points") => SeriesShape::Points,
        Some("keyed") => SeriesShape::Keyed,
        _ => return Err(broken()),
    };
    Ok(Some(HistoryEndpoint {
        request: request.into(),
        series_path: series_path.ok_or_else(broken)?.into(),
        date_path: date_path.ok_or_else(broken)?.into(),
        price_path: price_path.ok_or_else(broken)?.into(),
        shape,
    }))
}

/// Every row the adapter holds, as read.
pub(crate) struct Rows {
    pub(crate) units: Vec<UnitRow>,
    records: Vec<PriceSourceRecord>,
    pub(crate) base_unit: UnitId,
}

pub(crate) async fn read(conn: &mut SqliteConnection) -> Result<Rows> {
    let mut prices: HashMap<UnitId, Vec<WeeklyPrice>> = HashMap::new();
    for row in sqlx::query!(
        r#"SELECT
               unit_id    AS "unit_id!: UnitId",
               week       AS "week!: lib_core::Date",
               close      AS "close!: Money",
               open       AS "open?: Money",
               high       AS "high?: Money",
               low        AS "low?: Money",
               written_on AS "written_on!: lib_core::Timestamp"
           FROM unit_prices
           ORDER BY week"#
    )
    .fetch_all(&mut *conn)
    .await?
    {
        prices.entry(row.unit_id).or_default().push(WeeklyPrice {
            week: row.week,
            close: row.close,
            open: row.open,
            high: row.high,
            low: row.low,
            written_at: row.written_on,
        });
    }

    let units = sqlx::query!(
        r#"SELECT
               id                    AS "id!: UnitId",
               code,
               name,
               unit_kind             AS "unit_kind!: UnitKind",
               precision             AS "precision!: u8",
               price_source_id       AS "price_source_id!: PriceSourceId",
               price_symbol,
               quote_unit_id         AS "quote_unit_id!: UnitId",
               is_active,
               created_on            AS "created_on!: lib_core::Timestamp"
           FROM units"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| {
        // The table's CHECK holds it in range, so this refuses only a file edited by hand.
        let precision = Precision::new(row.precision).ok_or_else(|| {
            Error::UnitsBuilder(format!("unit {} has precision {}", row.id, row.precision))
        })?;
        Ok(UnitRow {
            id: row.id,
            code: row.code,
            name: row.name,
            kind: row.unit_kind,
            precision,
            link: PriceLink {
                source_id: row.price_source_id,
                symbol: row.price_symbol,
                quote: row.quote_unit_id,
            },
            prices: prices.remove(&row.id).unwrap_or_default(),
            is_active: row.is_active,
            created_on: Some(row.created_on.date_utc()),
        })
    })
    .collect::<Result<Vec<_>>>()?;

    let records = sqlx::query!(
        r#"SELECT
               id AS "id!: PriceSourceId",
               origin,
               name,
               updates,
               address,
               request,
               price_path,
               key_placement,
               key_name,
               headers,
               history_request,
               history_series_path,
               history_date_path,
               history_price_path,
               history_shape
           FROM price_sources"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| {
        let updates = parse_updates(&row.updates)?;
        if row.origin == BUILT_IN {
            return Ok(PriceSourceRecord::BuiltIn(BuiltInOverride {
                id: row.id,
                name: row.name,
                updates,
            }));
        }
        let auth = match (row.key_placement, row.key_name) {
            (Some(placement), Some(name)) => PriceSourceAuth::ApiKey {
                placement: parse_placement(&placement)?,
                name: name.into(),
                // A Custom source's key is always needed: only a built-in's may be optional.
                optional: false,
            },
            _ => PriceSourceAuth::None,
        };
        let missing =
            || Error::Validation(format!("Custom Price Source {} has no endpoint", row.id));
        Ok(PriceSourceRecord::Custom(CustomSource {
            id: row.id,
            name: row.name,
            endpoint: Endpoint {
                address: row.address.ok_or_else(missing)?.into(),
                request: row.request.ok_or_else(missing)?.into(),
                price_path: row.price_path.ok_or_else(missing)?.into(),
                auth,
                headers: parse_headers(row.id, row.headers.as_deref())?.into(),
                batch: None,
                history: history_endpoint(
                    row.id,
                    row.history_request,
                    row.history_series_path,
                    row.history_date_path,
                    row.history_price_path,
                    row.history_shape.as_deref(),
                )?
                .map(HistoryRef::from),
            },
            updates,
        }))
    })
    .collect::<Result<_>>()?;

    let base_unit = sqlx::query_scalar!(
        r#"SELECT base_unit_id AS "base_unit_id!: UnitId" FROM ledger WHERE id = 1"#
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| Error::NotFound("the Ledger has no base Unit; seed it first".into()))?;

    Ok(Rows {
        units,
        records,
        base_unit,
    })
}

const BUILT_IN: &str = "built_in";
const CUSTOM: &str = "custom";

fn updates_str(updates: Updates) -> &'static str {
    match updates {
        Updates::Every15Minutes => "every_15_minutes",
        Updates::Hourly => "hourly",
        Updates::Daily => "daily",
        Updates::ManualOnly => "manual_only",
    }
}

fn parse_updates(text: &str) -> Result<Updates> {
    match text {
        "every_15_minutes" => Ok(Updates::Every15Minutes),
        "hourly" => Ok(Updates::Hourly),
        "daily" => Ok(Updates::Daily),
        "manual_only" => Ok(Updates::ManualOnly),
        other => Err(Error::Validation(format!(
            "Unknown Price Source update interval {other}"
        ))),
    }
}

fn placement_str(placement: KeyPlacement) -> &'static str {
    match placement {
        KeyPlacement::Param => "param",
        KeyPlacement::Header => "header",
    }
}

fn parse_placement(text: &str) -> Result<KeyPlacement> {
    match text {
        "param" => Ok(KeyPlacement::Param),
        "header" => Ok(KeyPlacement::Header),
        other => Err(Error::Validation(format!(
            "Unknown API key placement {other}"
        ))),
    }
}

/// Each Unit as the other modules read it, in the order given: the one mapping from a Unit row to
/// `lib_core::UnitRef`. A reader that offers only some Units filters the rows before, or the refs
/// after, as its port says.
pub(crate) fn unit_refs<'a>(units: impl IntoIterator<Item = &'a UnitRow>) -> Vec<UnitRef> {
    units
        .into_iter()
        .map(|unit| UnitRef {
            id: unit.id,
            code: unit.code.clone(),
            name: unit.name.clone(),
            is_active: unit.is_active,
            precision: unit.precision.get(),
        })
        .collect()
}

/// `base`, while `units` still holds it: a new Account defaults to no Unit rather than one that
/// has gone.
pub(crate) fn held_base_unit(units: &[UnitRow], base: UnitId) -> Option<UnitId> {
    units.iter().any(|unit| unit.id == base).then_some(base)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use lib_units::contract::{self, PortsFactory, StoredPorts, snapshot};
    use lib_units::fake::InMemoryPorts;
    use lib_units::interactor::AddUnit;
    use sqlx::SqlitePool;
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    use super::*;
    use crate::commit::Commit;
    use crate::test_support::{TransactionReadsFactory, fixed_now};
    use crate::writer::{Gate, WriteFailure};

    impl StoredPorts for UnitsAdapter {
        fn split_mut<'a>(&'a mut self, usage: &'a dyn UnitUsage) -> PortsMut<'a> {
            UnitsAdapter::split_mut(self, usage)
        }
    }

    /// Adapters on one test database, sharing one pending batch. A reload commits, loads afresh,
    /// and fails the check if the writer reported a failure, so a write SQLite refuses can't pass
    /// unseen.
    struct AdapterFactory {
        writer: Writer,
        pending: PendingWrites,
        failures: mpsc::Receiver<WriteFailure>,
    }

    impl AdapterFactory {
        fn new(options: SqliteConnectOptions) -> Self {
            let (writer, failures) = Writer::spawn(options).expect("the test database opens");
            Self {
                pending: PendingWrites::new(writer.clone()),
                writer,
                failures,
            }
        }
    }

    /// `lib-transactions`' read check: each Unit is stored like the sample's first, with no price
    /// history and priced by Manual entry, and the first is the base Unit, which each is quoted in.
    #[sqlx::test(migrations = "migrations/client")]
    async fn transactions_read_the_units_rows(_: SqlitePoolOptions, options: SqliteConnectOptions) {
        fn store(writer: &Writer, rows: Vec<UnitRef>) {
            let template = InMemoryPorts::sample(fixed_now())
                .units
                .units
                .into_iter()
                .next()
                .expect("the sample has a Unit");
            let base = rows.first().expect("a Unit to store").id;
            let units = rows
                .into_iter()
                .map(|row| UnitRow {
                    id: row.id,
                    name: row.name,
                    code: row.code,
                    is_active: row.is_active,
                    precision: Precision::new(row.precision).expect("the contract's places fit"),
                    link: PriceLink::manual(base),
                    prices: Vec::new(),
                    ..template.clone()
                })
                .collect();
            UnitsAdapter::seed(writer, units, Vec::new(), base).expect("the Units are written");
        }
        lib_transactions::contract::unit_codes_read_back(&mut TransactionReadsFactory::new(
            options,
            store,
            crate::test_support::transaction_reads,
        ));
    }

    impl PortsFactory for AdapterFactory {
        type Ports = UnitsAdapter;

        fn create(&mut self, seed: InMemoryPorts) -> UnitsAdapter {
            UnitsAdapter::seed_from(&self.writer, seed).expect("the seed is written");
            UnitsAdapter::load(self.pending.clone()).expect("the seed loads")
        }

        fn reload(&mut self, _ports: UnitsAdapter) -> UnitsAdapter {
            self.pending.commit();
            let fresh = UnitsAdapter::load(self.pending.clone()).expect("the rows load");
            if let Ok(failure) = self.failures.try_recv() {
                panic!("a write failed: {failure:?}");
            }
            fresh
        }

        fn commit(&mut self, _ports: &mut UnitsAdapter) {
            self.pending.commit();
        }

        fn break_writes(&mut self, _ports: &mut UnitsAdapter) {
            self.writer
                .run(|pool| async move {
                    sqlx::query(
                        "CREATE TRIGGER refuse_units BEFORE INSERT ON units
                         BEGIN SELECT RAISE(ABORT, 'writes are refused'); END",
                    )
                    .execute(&pool)
                    .await?;
                    Ok(())
                })
                .expect("the trigger is created");
        }

        fn recover(&mut self, mut ports: UnitsAdapter) -> (UnitsAdapter, usize) {
            self.writer.flush().expect("the writer is running");
            let mut failures = 0;
            while let Ok(failure) = self.failures.try_recv() {
                if failure.domains == [Domain::Units] {
                    failures += 1;
                }
            }
            ports.reload().expect("the rows load");
            (ports, failures)
        }
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn written_rows_reload_the_same(_: SqlitePoolOptions, options: SqliteConnectOptions) {
        contract::written_rows_reload_the_same(&mut AdapterFactory::new(options));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn deleting_the_base_unit_with_a_move_lands_in_order(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::deleting_the_base_unit_with_a_move_lands_in_order(&mut AdapterFactory::new(
            options,
        ));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn deleting_a_quoted_unit_is_refused_and_writes_nothing(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::deleting_a_quoted_unit_is_refused_and_writes_nothing(&mut AdapterFactory::new(
            options,
        ));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn a_gone_quote_unit_is_refused_and_writes_nothing(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::a_gone_quote_unit_is_refused_and_writes_nothing(&mut AdapterFactory::new(
            options,
        ));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn deleting_a_custom_source_moves_its_units_to_manual_entry(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::deleting_a_custom_source_moves_its_units_to_manual_entry(
            &mut AdapterFactory::new(options),
        );
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn weekly_prices_reload_and_a_quote_change_clears_them(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::weekly_prices_reload_and_a_quote_change_clears_them(&mut AdapterFactory::new(
            options,
        ));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn recording_price_history_fills_only_the_empty_weeks(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::recording_price_history_fills_only_the_empty_weeks(&mut AdapterFactory::new(
            options,
        ));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn a_unit_keeps_the_day_it_was_first_stored(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let mut factory = AdapterFactory::new(options);
        let mut ports = factory.create(InMemoryPorts::sample(fixed_now()));
        // The column's default stamps the database's own day, so the test reads it from there
        // rather than from the wall clock.
        let today: lib_core::Date = factory
            .writer
            .run(|pool| async move {
                Ok(sqlx::query_scalar::<_, String>("SELECT date('now')")
                    .fetch_one(&pool)
                    .await?)
            })
            .expect("the database reads its day")
            .parse()
            .expect("an ISO date");
        let loaded = ports
            .units()
            .unit(UnitId::SEED_BTC)
            .expect("the sample's BTC");
        assert_eq!(
            loaded.created_on,
            Some(today),
            "seeded today, by the column's default"
        );

        let mut btc = loaded.clone();
        btc.created_on = None;
        btc.name = "Bitcoin core".into();
        ports.units.upsert_unit(btc);
        let mut old = loaded;
        old.id = UnitId::new();
        old.code = "OLD".into();
        old.created_on = Some(lib_core::Date::ymd(2019, 6, 5));
        ports.units.upsert_unit(old.clone());
        let ports = factory.reload(ports);

        assert_eq!(
            ports
                .units()
                .unit(UnitId::SEED_BTC)
                .and_then(|unit| unit.created_on),
            Some(today),
            "an edit keeps it"
        );
        assert_eq!(
            ports.units().unit(old.id).and_then(|unit| unit.created_on),
            old.created_on,
            "a Unit stored with one keeps it"
        );
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn a_failed_write_reloads_and_reports(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        contract::a_failed_write_reloads_and_reports(&mut AdapterFactory::new(options));
    }

    /// The contract covers one refused write; what it can't reach is the adapter's writer
    /// dropping the writes queued behind the failed one, held back here by a gate.
    #[sqlx::test(migrations = "migrations/client")]
    async fn a_failed_write_drops_the_queued_writes_and_the_adapter_reloads(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let mut factory = AdapterFactory::new(options);
        let mut adapter = factory.create(InMemoryPorts::sample(fixed_now()));
        let stored = snapshot(&mut adapter);
        let pending = factory.pending.clone();
        let add = |adapter: &mut UnitsAdapter, code: &str| {
            let usage = lib_units::fake::InMemoryUnitUsage::default();
            let ports = adapter.split_mut(&usage);
            AddUnit {
                id: UnitId::new(),
                code: code.into(),
                name: code.into(),
                kind: UnitKind::Currency,
                precision: Precision::of_kind(UnitKind::Currency),
                link: PriceLink::manual(UnitId::SEED_AUD),
                created_on: lib_core::Date::ymd(2026, 9, 19),
            }
            .run(ports.units, ports.price_sources)
            .expect("Manual entry exists");
            pending.commit();
        };

        let (gate, release) = Gate::batch();
        factory.writer.write(gate);
        // A second aud breaks units.code's UNIQUE; eur queues behind it.
        add(&mut adapter, "AUD");
        add(&mut adapter, "EUR");
        assert_eq!(
            adapter.units().units().len(),
            5,
            "memory runs ahead of the file"
        );
        release.send(()).expect("the gate is waiting");

        let failure = factory.failures.recv().expect("the failure is reported");
        assert_eq!(failure.domains, [Domain::Units]);
        assert!(matches!(failure.error, Error::Sqlx(_)));
        adapter.reload().expect("the rows load");
        assert_eq!(snapshot(&mut adapter), stored, "both writes are gone");
        let mut fresh = UnitsAdapter::load(factory.pending.clone()).expect("the rows load");
        assert_eq!(snapshot(&mut fresh), stored, "the queued EUR was dropped");
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn loading_an_empty_database_asks_for_a_seed(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let (writer, _failures) = Writer::spawn(options).unwrap();
        assert!(matches!(
            UnitsAdapter::load(PendingWrites::new(writer)).map(|_| ()),
            Err(Error::NotFound(_))
        ));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn no_table_stores_an_api_key(pool: SqlitePool) {
        let columns: Vec<(String, String)> = sqlx::query_as(
            "SELECT m.name, p.name FROM sqlite_master m, pragma_table_info(m.name) p
             WHERE m.type = 'table'",
        )
        .fetch_all(&pool)
        .await
        .unwrap();
        for (table, column) in &columns {
            let column = column.to_lowercase();
            assert!(
                !(column.contains("api_key") || column.contains("secret") || column == "key"),
                "{table}.{column} looks like it holds a key"
            );
        }
        let price_sources: Vec<&str> = columns
            .iter()
            .filter(|(table, _)| table == "price_sources")
            .map(|(_, column)| column.as_str())
            .collect();
        assert_eq!(
            price_sources,
            [
                "id",
                "origin",
                "name",
                "updates",
                "address",
                "request",
                "price_path",
                "key_placement",
                "key_name",
                "headers",
                "history_request",
                "history_series_path",
                "history_date_path",
                "history_price_path",
                "history_shape",
                "created_on",
                "updated_on"
            ],
            "only where a key goes and what it is called"
        );
    }

    /// The count is the rows' length after an upsert and a delete (#1365).
    #[sqlx::test(migrations = "migrations/client")]
    async fn the_unit_count_follows_the_rows(_: SqlitePoolOptions, options: SqliteConnectOptions) {
        let mut factory = AdapterFactory::new(options);
        let mut adapter = factory.create(InMemoryPorts::sample(fixed_now()));
        let usage = lib_units::fake::InMemoryUnitUsage::default();
        let held = adapter.units().units().len();
        assert_eq!(adapter.units().unit_count(), held);
        let mut unit = adapter.units().units()[0].clone();
        unit.id = UnitId::new();
        let id = unit.id;
        adapter.split_mut(&usage).units.upsert_unit(unit);
        assert_eq!(adapter.units().unit_count(), held + 1);
        assert_eq!(adapter.units().unit_count(), adapter.units().units().len());
        adapter.split_mut(&usage).units.delete_unit(id);
        assert_eq!(adapter.units().unit_count(), held);
        assert_eq!(adapter.units().unit_count(), adapter.units().units().len());
    }
}
