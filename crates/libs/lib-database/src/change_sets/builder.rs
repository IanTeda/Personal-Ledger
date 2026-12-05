//! # Change Set Builder
//!
//! Provides a fluent API for constructing [`ChangeSet`] records. Useful for tests, fixtures, and
//! Client-side code assembling Change Sets from a local edit before pushing them.

use super::ChangeSet;
use crate::Error;

/// Fluent builder for [`ChangeSet`] rows.
#[derive(Debug, Default, Clone)]
pub struct ChangeSetBuilder {
    id: Option<lib_core::RowID>,
    table_name: Option<String>,
    row_id: Option<lib_core::RowID>,
    field_name: Option<String>,
    value: Option<String>,
    hlc: Option<lib_core::HybridLogicalClock>,
    client_id: Option<lib_core::RowID>,
    version: Option<i64>,
    created_on: Option<lib_core::Timestamp>,
}

impl ChangeSetBuilder {
    /// Start building a new Change Set with no preset values.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Use an existing [`RowID`](lib_core::RowID) for the Change Set.
    #[must_use]
    pub fn with_id(mut self, id: lib_core::RowID) -> Self {
        self.id = Some(id);
        self
    }

    /// Set the target table name.
    #[must_use]
    pub fn with_table_name(mut self, table_name: impl Into<String>) -> Self {
        self.table_name = Some(table_name.into());
        self
    }

    /// Set the target row's identifier.
    #[must_use]
    pub fn with_row_id(mut self, row_id: lib_core::RowID) -> Self {
        self.row_id = Some(row_id);
        self
    }

    /// Set the target field name.
    #[must_use]
    pub fn with_field_name(mut self, field_name: impl Into<String>) -> Self {
        self.field_name = Some(field_name.into());
        self
    }

    /// Set the field's new value (`None` represents SQL `NULL`).
    #[must_use]
    pub fn with_value_opt(mut self, value: Option<String>) -> Self {
        self.value = value;
        self
    }

    /// Set the Hybrid Logical Clock timestamp.
    #[must_use]
    pub fn with_hlc(mut self, hlc: lib_core::HybridLogicalClock) -> Self {
        self.hlc = Some(hlc);
        self
    }

    /// Set the originating Client's stable identifier.
    #[must_use]
    pub fn with_client_id(mut self, client_id: lib_core::RowID) -> Self {
        self.client_id = Some(client_id);
        self
    }

    /// Provide an optional version number, defaulting to `0` when unset.
    #[must_use]
    pub fn with_version_opt(mut self, version: Option<i64>) -> Self {
        self.version = version;
        self
    }

    /// Provide the log-insertion timestamp, which [`build`](Self::build) requires: the caller
    /// reads it from its own Clock, so the builder never reads the real time (ADR-0066).
    #[must_use]
    pub fn with_created_on_opt(mut self, created_on: Option<lib_core::Timestamp>) -> Self {
        self.created_on = created_on;
        self
    }

    /// Build the [`ChangeSet`], returning an error when required fields are missing.
    pub fn build(self) -> crate::Result<ChangeSet> {
        let table_name = self.table_name.ok_or(Error::ChangeSetBuilder(
            "table_name is required but was not set".to_string(),
        ))?;
        let row_id = self.row_id.ok_or(Error::ChangeSetBuilder(
            "row_id is required but was not set".to_string(),
        ))?;
        let field_name = self.field_name.ok_or(Error::ChangeSetBuilder(
            "field_name is required but was not set".to_string(),
        ))?;
        let hlc = self.hlc.ok_or(Error::ChangeSetBuilder(
            "hlc is required but was not set".to_string(),
        ))?;
        let client_id = self.client_id.ok_or(Error::ChangeSetBuilder(
            "client_id is required but was not set".to_string(),
        ))?;
        let created_on = self.created_on.ok_or(Error::ChangeSetBuilder(
            "created_on is required but was not set".to_string(),
        ))?;

        Ok(ChangeSet {
            // clippy's unwrap_or_default suggestion is WRONG here: RowID::default()
            // is a nil (version 0) UUID, not a usable row id -- RowID's Decode requires
            // version 7. RowID::new() must run whenever no id was explicitly provided.
            #[expect(
                clippy::unwrap_or_default,
                reason = "RowID::default() is a nil UUID, not a usable row id"
            )]
            id: self.id.unwrap_or_else(lib_core::RowID::new),
            table_name,
            row_id,
            field_name,
            value: self.value,
            hlc,
            client_id,
            version: self.version.unwrap_or(0),
            created_on,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_refuses_an_unset_created_on() {
        let result = ChangeSetBuilder::new()
            .with_table_name("categories")
            .with_row_id(lib_core::RowID::mock())
            .with_field_name("description")
            .with_hlc(lib_core::HybridLogicalClock::mock())
            .with_client_id(lib_core::RowID::mock())
            .build();

        assert!(matches!(
            result,
            Err(Error::ChangeSetBuilder(message)) if message.contains("created_on")
        ));
    }
}
