//! # Balance Checks Builder
//!
//! Provides a fluent API for constructing [`BalanceChecks`] records, mirroring
//! the builder shape the other legacy entity modules share.

use super::BalanceChecks;
use crate::Error;

/// Fluent builder for [`BalanceChecks`] rows.
#[derive(Debug, Default, Clone)]
pub struct BalanceChecksBuilder {
    id: Option<lib_core::RowID>,
    account_id: Option<lib_core::RowID>,
    date: Option<lib_core::Date>,
    asserted_balance: Option<lib_core::Money>,
    created_on: Option<lib_core::Timestamp>,
    updated_on: Option<lib_core::Timestamp>,
}

impl BalanceChecksBuilder {
    /// Starts building a new Balance Check with no preset values.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Use an existing [`RowID`](lib_core::RowID) for the Balance Check.
    #[must_use]
    pub fn with_id(mut self, id: lib_core::RowID) -> Self {
        self.id = Some(id);
        self
    }

    /// Set the Account this Balance Check asserts a Balance for.
    #[must_use]
    pub fn with_account_id(mut self, account_id: lib_core::RowID) -> Self {
        self.account_id = Some(account_id);
        self
    }

    /// Set the point in time this assertion is made as of.
    #[must_use]
    pub fn with_date(mut self, date: lib_core::Date) -> Self {
        self.date = Some(date);
        self
    }

    /// Set the asserted Balance.
    #[must_use]
    pub fn with_asserted_balance(mut self, asserted_balance: lib_core::Money) -> Self {
        self.asserted_balance = Some(asserted_balance);
        self
    }

    /// Provide an optional creation timestamp, defaulting to now when unset.
    #[must_use]
    pub fn with_created_on_opt(mut self, created_on: Option<lib_core::Timestamp>) -> Self {
        self.created_on = created_on;
        self
    }

    /// Provide an optional update timestamp, defaulting to now when unset.
    #[must_use]
    pub fn with_updated_on_opt(mut self, updated_on: Option<lib_core::Timestamp>) -> Self {
        self.updated_on = updated_on;
        self
    }

    /// Build the [`BalanceChecks`], returning an error when required fields are missing.
    pub fn build(self) -> crate::Result<BalanceChecks> {
        let account_id = self.account_id.ok_or(Error::BalanceChecksBuilder(
            "account_id is required but was not set".to_string(),
        ))?;
        let date = self.date.ok_or(Error::BalanceChecksBuilder(
            "date is required but was not set".to_string(),
        ))?;
        let asserted_balance = self.asserted_balance.ok_or(Error::BalanceChecksBuilder(
            "asserted_balance is required but was not set".to_string(),
        ))?;

        let created_on = self.created_on.ok_or(Error::BalanceChecksBuilder(
            "created_on is required but was not set".to_string(),
        ))?;
        let updated_on = self.updated_on.ok_or(Error::BalanceChecksBuilder(
            "updated_on is required but was not set".to_string(),
        ))?;

        Ok(BalanceChecks {
            // clippy's unwrap_or_default suggestion is WRONG here: RowID::default()
            // is a nil (version 0) UUID, not a usable row id -- RowID's Decode requires
            // version 7. RowID::new() must run whenever no id was explicitly provided.
            #[expect(
                clippy::unwrap_or_default,
                reason = "RowID::default() is a nil UUID, not a usable row id"
            )]
            id: self.id.unwrap_or_else(lib_core::RowID::new),
            account_id,
            date,
            asserted_balance,
            created_on,
            updated_on,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at() -> lib_core::Timestamp {
        lib_core::Timestamp::at(
            lib_core::Date::ymd(2026, 1, 1),
            lib_core::TimeOfDay::MIDNIGHT,
        )
    }

    fn complete() -> BalanceChecksBuilder {
        BalanceChecksBuilder::new()
            .with_account_id(lib_core::RowID::new())
            .with_date(lib_core::Date::ymd(2026, 1, 1))
            .with_asserted_balance(lib_core::Money::mock())
    }

    #[test]
    fn build_refuses_an_unset_created_on() {
        let result = complete().with_updated_on_opt(Some(at())).build();
        assert!(matches!(result, Err(Error::BalanceChecksBuilder(m)) if m.contains("created_on")));
    }

    #[test]
    fn build_refuses_an_unset_updated_on() {
        let result = complete().with_created_on_opt(Some(at())).build();
        assert!(matches!(result, Err(Error::BalanceChecksBuilder(m)) if m.contains("updated_on")));
    }
}
