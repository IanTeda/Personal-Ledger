//! # Budget Period Domain Module
//!
//! How often a Budget's limit recurs (FR.23, `GLOSSARY.md`'s Budget entry): Weekly, Monthly,
//! Quarterly, or Yearly.

/// How often a Budget's limit recurs.
#[derive(Debug, Clone, Default, PartialEq, PartialOrd, serde::Deserialize, serde::Serialize)]
pub enum BudgetPeriod {
    /// An ISO week, Monday to Sunday.
    Weekly,

    /// A calendar month.
    #[default]
    Monthly,

    /// A calendar quarter (Jan-Mar, Apr-Jun, Jul-Sep, Oct-Dec).
    Quarterly,

    /// A calendar year.
    Yearly,
}

/// Error type for [`BudgetPeriod`] parsing operations.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum BudgetPeriodError {
    /// The provided string is not a valid Budget Period.
    #[error("Invalid budget period: {0}")]
    InvalidBudgetPeriod(String),
}

impl std::fmt::Display for BudgetPeriod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for BudgetPeriod {
    type Err = BudgetPeriodError;

    /// Parses a string to a [`BudgetPeriod`] variant (case-insensitive).
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "weekly" => Ok(BudgetPeriod::Weekly),
            "monthly" => Ok(BudgetPeriod::Monthly),
            "quarterly" => Ok(BudgetPeriod::Quarterly),
            "yearly" => Ok(BudgetPeriod::Yearly),
            _ => Err(BudgetPeriodError::InvalidBudgetPeriod(s.to_string())),
        }
    }
}

impl BudgetPeriod {
    /// Returns the string representation stored in the database.
    pub fn as_str(&self) -> &'static str {
        match self {
            BudgetPeriod::Weekly => "weekly",
            BudgetPeriod::Monthly => "monthly",
            BudgetPeriod::Quarterly => "quarterly",
            BudgetPeriod::Yearly => "yearly",
        }
    }

    /// Returns every variant, useful for validation or a TUI picker.
    pub fn all() -> &'static [BudgetPeriod] {
        &[
            BudgetPeriod::Weekly,
            BudgetPeriod::Monthly,
            BudgetPeriod::Quarterly,
            BudgetPeriod::Yearly,
        ]
    }

    /// Picks a random variant — test-only mock data.
    pub fn mock() -> Self {
        use fake::Fake;

        let all = Self::all();
        let index: usize = (0..all.len()).fake();
        all[index].clone()
    }
}

#[cfg(feature = "sqlx")]
impl sqlx::Type<sqlx::Sqlite> for BudgetPeriod {
    fn type_info() -> sqlx::sqlite::SqliteTypeInfo {
        <String as sqlx::Type<sqlx::Sqlite>>::type_info()
    }
}

#[cfg(feature = "sqlx")]
impl<'r> sqlx::Decode<'r, sqlx::Sqlite> for BudgetPeriod {
    fn decode(value: sqlx::sqlite::SqliteValueRef<'r>) -> Result<Self, sqlx::error::BoxDynError> {
        let s = <String as sqlx::Decode<sqlx::Sqlite>>::decode(value)?;
        use std::str::FromStr;
        Ok(BudgetPeriod::from_str(&s)?)
    }
}

#[cfg(feature = "sqlx")]
impl<'q> sqlx::Encode<'q, sqlx::Sqlite> for BudgetPeriod {
    fn encode_by_ref(
        &self,
        buf: &mut <sqlx::Sqlite as sqlx::Database>::ArgumentBuffer<'q>,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        <String as sqlx::Encode<'q, sqlx::Sqlite>>::encode(self.as_str().to_string(), buf)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn round_trips_through_as_str_and_from_str() {
        for period in BudgetPeriod::all() {
            assert_eq!(&BudgetPeriod::from_str(period.as_str()).unwrap(), period);
        }
    }

    #[test]
    fn from_str_is_case_insensitive() {
        assert_eq!(BudgetPeriod::from_str("WEEKLY"), Ok(BudgetPeriod::Weekly));
        assert_eq!(BudgetPeriod::from_str("Yearly"), Ok(BudgetPeriod::Yearly));
    }

    #[test]
    fn from_str_rejects_unknown_values() {
        assert!(BudgetPeriod::from_str("bogus").is_err());
    }

    #[test]
    fn default_is_monthly() {
        assert_eq!(BudgetPeriod::default(), BudgetPeriod::Monthly);
    }

    #[test]
    fn mock_returns_a_valid_variant() {
        let period = BudgetPeriod::mock();
        assert!(BudgetPeriod::all().contains(&period));
    }
}
