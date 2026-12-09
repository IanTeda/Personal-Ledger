//! The Assistant Permissions adapter (ADR-0076): the rows of `assistant_permissions` and their
//! levels on `assistant_permission_levels`, held in memory and written through the shared writer
//! (ADR-0041, ADR-0046). `lib-assistant`'s port, which finds a Permission by its name key, is
//! `ports/assistant_permissions.rs`' over the store; this file only keeps rows by id.
//!
//! A write of a Permission replaces it whole, its levels included, so its levels are deleted and
//! written again in the same batch. A use writes only `last_used`, which the store records
//! outside History.

use std::collections::HashMap;

use lib_assistant::{Access, AccessLevels, Approval, AssistantPermission, name_key};
use lib_core::{Date, RowID};
use sqlx::SqliteConnection;

use crate::commit::PendingWrites;
use crate::writer::{BoxFuture, Change, Domain};
use crate::{Error, Result};

/// One Assistant Permission as the Ledger keeps it: its row's id, which History keys its images
/// by, and the Permission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPermission {
    pub id: RowID,
    pub permission: AssistantPermission,
}

/// The Permissions in memory, for the tests and the in-memory Sample Ledger.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InMemoryPermissionRows {
    pub rows: Vec<StoredPermission>,
}

impl InMemoryPermissionRows {
    pub(crate) fn upsert(&mut self, row: StoredPermission) {
        upsert(&mut self.rows, row);
    }

    pub(crate) fn delete(&mut self, id: RowID) {
        self.rows.retain(|row| row.id != id);
    }

    pub(crate) fn record_use(&mut self, id: RowID, date: Date) {
        if let Some(row) = self.rows.iter_mut().find(|row| row.id == id) {
            row.permission.last_used = Some(date);
        }
    }
}

/// Replaces the row with `row`'s id, or adds it, keeping the rows in name-key order.
fn upsert(rows: &mut Vec<StoredPermission>, row: StoredPermission) {
    match rows.iter_mut().find(|held| held.id == row.id) {
        Some(held) => *held = row,
        None => rows.push(row),
    }
    rows.sort_by_key(|row| name_key(&row.permission.name));
}

/// The Permissions, held in memory and written through the shared writer.
pub struct AssistantPermissionsAdapter {
    rows: InMemoryPermissionRows,
    pending: PendingWrites,
}

impl AssistantPermissionsAdapter {
    /// Loads every Permission through `pending`'s writer, blocking until they are read.
    ///
    /// # Errors
    /// Returns the error of the read, or [`Error::Validation`] for an approve or level the schema's
    /// checks should have refused.
    #[tracing::instrument(
        name = "Load the Assistant Permissions",
        level = "debug",
        skip_all,
        err
    )]
    pub fn load(pending: PendingWrites) -> Result<Self> {
        let rows = pending.writer().run(|pool| async move {
            let mut conn = pool.acquire().await?;
            read(&mut conn).await
        })?;
        tracing::debug!(rows = rows.len(), "Loaded the Assistant Permissions");
        Ok(Self {
            rows: InMemoryPermissionRows { rows },
            pending,
        })
    }

    /// Drops the Permissions' writes not yet committed and loads the rows again, blocking.
    ///
    /// # Errors
    /// Returns the error of the read; memory is left as it was then.
    #[tracing::instrument(
        name = "Reload the Assistant Permissions",
        level = "debug",
        skip_all,
        err
    )]
    pub fn reload(&mut self) -> Result<()> {
        let fresh = Self::load(self.pending.clone())?;
        self.rows = fresh.rows;
        self.pending.discard(Domain::AssistantPermissions);
        Ok(())
    }

    /// Writes `rows` on `conn`, each an upsert by id, so seeding again leaves the same rows.
    ///
    /// # Errors
    /// Returns the error of a write.
    pub(crate) async fn seed_in(
        conn: &mut SqliteConnection,
        rows: &[StoredPermission],
    ) -> Result<()> {
        for row in rows {
            write_permission(conn, row).await?;
        }
        Ok(())
    }

    pub fn permissions(&self) -> &[StoredPermission] {
        &self.rows.rows
    }

    pub fn upsert_permission(&mut self, row: StoredPermission) {
        self.rows.upsert(row.clone());
        self.pending.push(PermissionsChange::Upsert(row));
    }

    pub fn delete_permission(&mut self, id: RowID) {
        self.rows.delete(id);
        self.pending.push(PermissionsChange::Delete(id));
    }

    pub fn record_use(&mut self, id: RowID, date: Date) {
        if self.rows.rows.iter().any(|row| row.id == id) {
            self.rows.record_use(id, date);
            self.pending.push(PermissionsChange::Used(id, date));
        }
    }
}

/// One queued write of a Permission.
enum PermissionsChange {
    Upsert(StoredPermission),
    Delete(RowID),
    Used(RowID, Date),
}

impl Change for PermissionsChange {
    fn domain(&self) -> Domain {
        Domain::AssistantPermissions
    }

    fn apply<'c>(self: Box<Self>, conn: &'c mut SqliteConnection) -> BoxFuture<'c, Result<()>> {
        Box::pin(async move {
            match *self {
                Self::Upsert(row) => write_permission(conn, &row).await,
                // Its levels go with it, by the table's ON DELETE CASCADE.
                Self::Delete(id) => {
                    sqlx::query!("DELETE FROM assistant_permissions WHERE id = ?", id)
                        .execute(&mut *conn)
                        .await?;
                    Ok(())
                }
                Self::Used(id, date) => {
                    sqlx::query!(
                        "UPDATE assistant_permissions SET last_used = ? WHERE id = ?",
                        date,
                        id
                    )
                    .execute(&mut *conn)
                    .await?;
                    Ok(())
                }
            }
        })
    }
}

fn approve_text(approve: Approval) -> &'static str {
    match approve {
        Approval::Ask => "ask",
        Approval::Auto => "auto",
    }
}

/// A level as the table keeps it; `None` for Off, which is never kept.
fn level_text(level: Access) -> Option<&'static str> {
    match level {
        Access::Off => None,
        Access::Read => Some("read"),
        Access::ReadWrite => Some("read-write"),
    }
}

/// Writes the Permission's row and replaces its levels.
async fn write_permission(conn: &mut SqliteConnection, row: &StoredPermission) -> Result<()> {
    let permission = &row.permission;
    let key = name_key(&permission.name);
    let approve = approve_text(permission.approve);
    sqlx::query!(
        "INSERT INTO assistant_permissions (id, name, name_key, approve, last_used)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (id) DO UPDATE SET
             name = excluded.name,
             name_key = excluded.name_key,
             approve = excluded.approve,
             last_used = excluded.last_used",
        row.id,
        permission.name,
        key,
        approve,
        permission.last_used,
    )
    .execute(&mut *conn)
    .await?;
    sqlx::query!(
        "DELETE FROM assistant_permission_levels WHERE permission_id = ?",
        row.id
    )
    .execute(&mut *conn)
    .await?;
    for (domain, level) in permission.levels.iter() {
        let Some(level) = level_text(level) else {
            continue;
        };
        sqlx::query!(
            "INSERT INTO assistant_permission_levels (permission_id, domain, level)
             VALUES (?, ?, ?)",
            row.id,
            domain,
            level,
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// The Permission of the Assistant named `name`, by its name key, with its levels; none where the
/// Ledger gives it none. The MCP server's per-request read over its read-only pool (ADR-0076): the
/// table is a few rows, so it reads them all as a load does and keeps the one.
pub(crate) async fn read_permission(
    conn: &mut SqliteConnection,
    name: &str,
) -> Result<Option<AssistantPermission>> {
    let key = name_key(name);
    Ok(read(conn)
        .await?
        .into_iter()
        .map(|row| row.permission)
        .find(|permission| name_key(&permission.name) == key))
}

/// Every Permission with its levels, in name-key order.
async fn read(conn: &mut SqliteConnection) -> Result<Vec<StoredPermission>> {
    let mut levels: HashMap<RowID, AccessLevels> = HashMap::new();
    let level_rows = sqlx::query!(
        r#"SELECT permission_id AS "permission_id!: RowID", domain, level
           FROM assistant_permission_levels"#
    )
    .fetch_all(&mut *conn)
    .await?;
    for row in level_rows {
        let level = match row.level.as_str() {
            "read" => Access::Read,
            "read-write" => Access::ReadWrite,
            other => {
                return Err(Error::Validation(format!(
                    "Assistant Permission {} has the level {other:?}",
                    row.permission_id
                )));
            }
        };
        levels
            .entry(row.permission_id)
            .or_default()
            .set(&row.domain, level);
    }
    sqlx::query!(
        r#"SELECT id AS "id!: RowID", name, approve, last_used AS "last_used?: Date"
           FROM assistant_permissions
           ORDER BY name_key"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| {
        let approve = match row.approve.as_str() {
            "ask" => Approval::Ask,
            "auto" => Approval::Auto,
            other => {
                return Err(Error::Validation(format!(
                    "Assistant Permission {} has the approve {other:?}",
                    row.id
                )));
            }
        };
        Ok(StoredPermission {
            id: row.id,
            permission: AssistantPermission {
                name: row.name,
                levels: levels.remove(&row.id).unwrap_or_default(),
                approve,
                last_used: row.last_used,
            },
        })
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use lib_assistant::AssistantPermissions;
    use lib_assistant::contract::{self, PermissionsFactory};
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};

    use super::*;
    use crate::commit::Commit as _;
    use crate::ports::StoredAssistantPermissionsPorts;
    use crate::writer::Writer;

    /// The port over the adapter on a test database, with the batch its writes join.
    struct OnFile {
        writer: Writer,
        pending: PendingWrites,
        ports: StoredAssistantPermissionsPorts,
    }

    impl OnFile {
        fn load(writer: Writer) -> Self {
            let pending = PendingWrites::new(writer.clone());
            let adapter =
                AssistantPermissionsAdapter::load(pending.clone()).expect("the rows load");
            Self {
                writer,
                pending,
                ports: StoredAssistantPermissionsPorts::new(Rc::new(RefCell::new(adapter))),
            }
        }
    }

    impl AssistantPermissions for OnFile {
        fn list(&self) -> Vec<AssistantPermission> {
            self.ports.list()
        }

        fn set_level(&mut self, name: &str, domain: &str, level: Access) {
            self.ports.set_level(name, domain, level);
        }

        fn set_approve(&mut self, name: &str, approve: Approval) {
            self.ports.set_approve(name, approve);
        }

        fn remove(&mut self, name: &str) {
            self.ports.remove(name);
        }

        fn record_use(&mut self, name: &str, date: Date) {
            self.ports.record_use(name, date);
        }
    }

    /// One test database, emptied for each check.
    struct AdapterFactory {
        writer: Writer,
    }

    impl PermissionsFactory for AdapterFactory {
        type Permissions = OnFile;

        fn empty(&mut self) -> OnFile {
            self.writer
                .run(|pool| async move {
                    sqlx::query("DELETE FROM assistant_permissions")
                        .execute(&pool)
                        .await?;
                    Ok(())
                })
                .expect("the rows are cleared");
            OnFile::load(self.writer.clone())
        }

        /// Commits, waits for the writes to land, fails if one didn't, and loads afresh.
        fn reload(&mut self, permissions: OnFile) -> OnFile {
            permissions.pending.commit();
            permissions.writer.flush().expect("the writer is running");
            OnFile::load(permissions.writer)
        }
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn the_adapter_keeps_the_permissions_contract(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let (writer, failures) = Writer::spawn(options).expect("the test database opens");
        contract::run_permissions(&mut AdapterFactory { writer });
        assert!(failures.try_recv().is_err(), "every write landed");
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn removing_a_permission_leaves_none_of_its_levels_in_the_file(
        _: SqlitePoolOptions,
        options: SqliteConnectOptions,
    ) {
        let (writer, _failures) = Writer::spawn(options).expect("the test database opens");
        let mut factory = AdapterFactory {
            writer: writer.clone(),
        };
        let mut permissions = factory.empty();
        permissions.set_level("Claude Code", "tags", Access::Read);
        let mut permissions = factory.reload(permissions);
        permissions.remove("claude code");
        factory.reload(permissions);

        let levels: i64 = writer
            .run(|pool| async move {
                Ok(
                    sqlx::query_scalar("SELECT COUNT(*) FROM assistant_permission_levels")
                        .fetch_one(&pool)
                        .await?,
                )
            })
            .expect("the levels count");
        assert_eq!(levels, 0);
    }
}
