//! # Budget Period Domain Module
//!
//! How often a Budget's limit recurs (FR.23, `GLOSSARY.md`'s Budget entry): Weekly, Monthly,
//! Quarterly, or Yearly. [`Self::current_bounds`] computes the current period's calendar
//! boundaries — always a fixed calendar boundary (ISO week Monday-start, calendar month,
//! calendar quarter, calendar year), never a rolling window anchored to the Budget's own
//! creation date, so every Budget shares one predictable period grid.

use crate::{Date, Weekday};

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

    /// The inclusive `[start, end]` calendar bounds of the period containing `today`.
    pub fn current_bounds(&self, today: Date) -> (Date, Date) {
        match self {
            BudgetPeriod::Weekly => {
                let days_since_monday = match today.weekday() {
                    Weekday::Monday => 0,
                    Weekday::Tuesday => 1,
                    Weekday::Wednesday => 2,
                    Weekday::Thursday => 3,
                    Weekday::Friday => 4,
                    Weekday::Saturday => 5,
                    Weekday::Sunday => 6,
                };
                let start = today.add_days(-days_since_monday);
                (start, start.add_days(6))
            }
            BudgetPeriod::Monthly => (today.first_of_month(), today.last_of_month()),
            BudgetPeriod::Quarterly => {
                let quarter_start_month = ((today.month() - 1) / 3) * 3 + 1;
                let start = Date::ymd(today.year(), quarter_start_month, 1);
                (start, start.add_months(2).last_of_month())
            }
            BudgetPeriod::Yearly => (
                Date::ymd(today.year(), 1, 1),
                Date::ymd(today.year(), 12, 31),
            ),
        }
    }

    /// How far through the current period `today` is, as a fraction from `0.0` (the first
    /// day) to `1.0` (the last day) — the "today" line's position on a progress bar.
    pub fn progress_fraction(&self, today: Date) -> f64 {
        let (start, end) = self.current_bounds(today);
        let total_days = f64::from(start.days_until(end).max(1));
        let elapsed_days = f64::from(start.days_until(today)).clamp(0.0, total_days);
        elapsed_days / total_days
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

    #[test]
    fn monthly_bounds_cover_the_whole_calendar_month() {
        let today = Date::ymd(2026, 2, 15);
        let (start, end) = BudgetPeriod::Monthly.current_bounds(today);
        assert_eq!(start, Date::ymd(2026, 2, 1));
        assert_eq!(end, Date::ymd(2026, 2, 28));
    }

    #[test]
    fn monthly_bounds_handle_a_leap_february() {
        let today = Date::ymd(2028, 2, 10);
        let (_, end) = BudgetPeriod::Monthly.current_bounds(today);
        assert_eq!(end, Date::ymd(2028, 2, 29));
    }

    #[test]
    fn weekly_bounds_start_on_monday() {
        // 2026-02-18 is a Wednesday.
        let today = Date::ymd(2026, 2, 18);
        let (start, end) = BudgetPeriod::Weekly.current_bounds(today);
        assert_eq!(start.weekday(), Weekday::Monday);
        assert_eq!(start, Date::ymd(2026, 2, 16));
        assert_eq!(end, Date::ymd(2026, 2, 22));
    }

    #[test]
    fn quarterly_bounds_cover_a_calendar_quarter() {
        let today = Date::ymd(2026, 5, 3);
        let (start, end) = BudgetPeriod::Quarterly.current_bounds(today);
        assert_eq!(start, Date::ymd(2026, 4, 1));
        assert_eq!(end, Date::ymd(2026, 6, 30));
    }

    #[test]
    fn quarterly_bounds_handle_the_final_quarter_rolling_into_next_year() {
        let today = Date::ymd(2026, 11, 20);
        let (start, end) = BudgetPeriod::Quarterly.current_bounds(today);
        assert_eq!(start, Date::ymd(2026, 10, 1));
        assert_eq!(end, Date::ymd(2026, 12, 31));
    }

    #[test]
    fn yearly_bounds_cover_the_whole_calendar_year() {
        let today = Date::ymd(2026, 7, 4);
        let (start, end) = BudgetPeriod::Yearly.current_bounds(today);
        assert_eq!(start, Date::ymd(2026, 1, 1));
        assert_eq!(end, Date::ymd(2026, 12, 31));
    }

    #[test]
    fn progress_fraction_is_zero_on_the_first_day_and_one_on_the_last() {
        let first = Date::ymd(2026, 3, 1);
        let last = Date::ymd(2026, 3, 31);
        assert_eq!(BudgetPeriod::Monthly.progress_fraction(first), 0.0);
        assert_eq!(BudgetPeriod::Monthly.progress_fraction(last), 1.0);
    }

    #[test]
    fn progress_fraction_is_roughly_halfway_mid_month() {
        // February 2026 has 28 days; day 15 (index 14) is roughly the midpoint.
        let mid = Date::ymd(2026, 2, 15);
        let fraction = BudgetPeriod::Monthly.progress_fraction(mid);
        assert!(fraction > 0.4 && fraction < 0.6, "fraction was {fraction}");
    }
}
