//! # Payee Totals
//!
//! FR.36: the sum of Split amounts per Payee over a date range, scoped to a single
//! Unit (aggregating every Account denominated in it) or a single Account, at a time.
//! It is driven by the matching Transactions themselves: Payees can
//! number in the dozens or hundreds (often auto-created from typed text, see ADR-0012), so
//! only a Payee with at least one matching Transaction in range appears — no zero-sum rows.
//! An inactive Payee still appears if it has a matching Transaction: `is_active` governs
//! whether a Payee is offered for *new* Transactions, not whether its past activity counts.
//! Splits with no Payee (`payee_id IS NULL`, FR.16's optional Payee) are excluded.
//! Shows the raw signed sum per Payee, same reasoning as Category-total: a Payee can receive
//! both outgoing and incoming Transactions (e.g. an employer), so negating would be wrong.
//! Grouped and summed in Rust via `BigDecimal`, not SQL `SUM()`/`GROUP BY`, since `Money` is
//! stored as arbitrary-precision TEXT that SQLite's own `SUM()` can't total correctly.

impl crate::Payees {
    /// The signed Transaction total for every Payee with at least one matching Transaction,
    /// within `scope` and `[start, end]` (inclusive).
    ///
    /// # Errors
    /// Returns an error if the underlying query fails.
    #[tracing::instrument(name = "Compute Payee totals: ", level = "debug", skip(pool))]
    pub async fn totals(
        scope: crate::TransactionScope,
        start: lib_core::Date,
        end: lib_core::Date,
        pool: &sqlx::Pool<sqlx::Sqlite>,
    ) -> crate::Result<Vec<(lib_core::RowID, lib_core::Money)>> {
        let rows: Vec<(lib_core::RowID, lib_core::Money)> = match scope {
            crate::TransactionScope::Unit(unit_id) => sqlx::query!(
                r#"
                    SELECT s.payee_id AS "payee_id!: lib_core::RowID", s.amount AS "amount!: lib_core::Money"
                    FROM splits s
                    JOIN transactions t ON s.transaction_id = t.id
                    JOIN accounts a ON t.account_id = a.id
                    WHERE s.payee_id IS NOT NULL
                      AND a.unit_id = ?
                      AND t.date >= ?
                      AND t.date <= ?
                "#,
                unit_id,
                start,
                end
            )
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(|row| (row.payee_id, row.amount))
            .collect(),
            crate::TransactionScope::Account(account_id) => sqlx::query!(
                r#"
                    SELECT s.payee_id AS "payee_id!: lib_core::RowID", s.amount AS "amount!: lib_core::Money"
                    FROM splits s
                    JOIN transactions t ON s.transaction_id = t.id
                    WHERE s.payee_id IS NOT NULL
                      AND t.account_id = ?
                      AND t.date >= ?
                      AND t.date <= ?
                "#,
                account_id,
                start,
                end
            )
            .fetch_all(pool)
            .await?
            .into_iter()
            .map(|row| (row.payee_id, row.amount))
            .collect(),
        };

        // RowID isn't Hash, so group with a linear scan, matching this codebase's usual
        // small-collection id-lookup convention rather than pulling in a HashMap.
        let mut sums: Vec<(lib_core::RowID, bigdecimal::BigDecimal)> = Vec::new();
        for (payee_id, amount) in rows {
            match sums.iter_mut().find(|(id, _)| *id == payee_id) {
                Some((_, sum)) => *sum += &amount.0,
                None => sums.push((payee_id, amount.0)),
            }
        }

        Ok(sums
            .into_iter()
            .map(|(id, sum)| (id, lib_core::Money::from(sum)))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use sqlx::SqlitePool;

    async fn seed_unit_and_account(pool: &SqlitePool) -> (lib_core::RowID, lib_core::RowID) {
        let unit = crate::Units::mock().insert(pool).await.unwrap();
        let account = crate::test_support::insert_account(pool, unit.id).await;
        (unit.id, account)
    }

    async fn seed_category(pool: &SqlitePool) -> lib_core::RowID {
        crate::test_support::insert_category(pool, lib_core::CategoryTypes::Expense).await
    }

    async fn seed_payee(pool: &SqlitePool, is_active: bool) -> lib_core::RowID {
        let mut payee = crate::Payees::mock();
        payee.is_active = is_active;
        payee.insert(pool).await.unwrap().id
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn totals_sums_signed_amounts_per_payee(pool: SqlitePool) {
        let category_id = seed_category(&pool).await;
        let (unit_id, account_id) = seed_unit_and_account(&pool).await;
        let payee_id = seed_payee(&pool, true).await;

        for amount in ["-20", "-30", "5"] {
            crate::test_support::OneSplit {
                payee_id: Some(payee_id),
                ..crate::test_support::OneSplit::new(
                    account_id,
                    category_id,
                    amount,
                    lib_core::Date::ymd(2026, 1, 15),
                )
            }
            .insert(&pool)
            .await;
        }

        let totals = crate::Payees::totals(
            crate::TransactionScope::Unit(unit_id),
            lib_core::Date::ymd(2026, 1, 1),
            lib_core::Date::ymd(2026, 1, 31),
            &pool,
        )
        .await
        .unwrap();

        assert_eq!(totals.len(), 1);
        assert_eq!(totals[0], (payee_id, "-45".parse().unwrap()));
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn totals_excludes_payees_with_no_matching_transaction(pool: SqlitePool) {
        let (unit_id, _) = seed_unit_and_account(&pool).await;
        seed_payee(&pool, true).await;

        let totals = crate::Payees::totals(
            crate::TransactionScope::Unit(unit_id),
            lib_core::Date::ymd(2026, 1, 1),
            lib_core::Date::ymd(2026, 1, 31),
            &pool,
        )
        .await
        .unwrap();

        assert!(
            totals.is_empty(),
            "a Payee with no matching Transaction must not appear"
        );
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn totals_includes_an_inactive_payee_with_a_matching_transaction(pool: SqlitePool) {
        let category_id = seed_category(&pool).await;
        let (unit_id, account_id) = seed_unit_and_account(&pool).await;
        let payee_id = seed_payee(&pool, false).await;

        crate::test_support::OneSplit {
            payee_id: Some(payee_id),
            ..crate::test_support::OneSplit::new(
                account_id,
                category_id,
                "-10",
                lib_core::Date::ymd(2026, 1, 15),
            )
        }
        .insert(&pool)
        .await;

        let totals = crate::Payees::totals(
            crate::TransactionScope::Unit(unit_id),
            lib_core::Date::ymd(2026, 1, 1),
            lib_core::Date::ymd(2026, 1, 31),
            &pool,
        )
        .await
        .unwrap();

        assert_eq!(totals.len(), 1);
        assert_eq!(totals[0].0, payee_id);
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn totals_excludes_transactions_with_no_payee(pool: SqlitePool) {
        let category_id = seed_category(&pool).await;
        let (unit_id, account_id) = seed_unit_and_account(&pool).await;

        crate::test_support::OneSplit::new(
            account_id,
            category_id,
            "-10",
            lib_core::Date::ymd(2026, 1, 15),
        )
        .insert(&pool)
        .await;

        let totals = crate::Payees::totals(
            crate::TransactionScope::Unit(unit_id),
            lib_core::Date::ymd(2026, 1, 1),
            lib_core::Date::ymd(2026, 1, 31),
            &pool,
        )
        .await
        .unwrap();

        assert!(totals.is_empty());
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn totals_excludes_transactions_outside_the_date_range(pool: SqlitePool) {
        let category_id = seed_category(&pool).await;
        let (unit_id, account_id) = seed_unit_and_account(&pool).await;
        let payee_id = seed_payee(&pool, true).await;

        crate::test_support::OneSplit {
            payee_id: Some(payee_id),
            ..crate::test_support::OneSplit::new(
                account_id,
                category_id,
                "-999",
                lib_core::Date::ymd(2026, 2, 1),
            )
        }
        .insert(&pool)
        .await;

        let totals = crate::Payees::totals(
            crate::TransactionScope::Unit(unit_id),
            lib_core::Date::ymd(2026, 1, 1),
            lib_core::Date::ymd(2026, 1, 31),
            &pool,
        )
        .await
        .unwrap();

        assert!(totals.is_empty());
    }

    #[sqlx::test(migrations = "migrations/client")]
    async fn account_scope_excludes_other_accounts_in_the_same_unit(pool: SqlitePool) {
        let category_id = seed_category(&pool).await;
        let (unit_id, account_id) = seed_unit_and_account(&pool).await;
        let other_account = crate::test_support::insert_account(&pool, unit_id).await;
        let payee_id = seed_payee(&pool, true).await;

        crate::test_support::OneSplit {
            payee_id: Some(payee_id),
            ..crate::test_support::OneSplit::new(
                other_account,
                category_id,
                "-100",
                lib_core::Date::ymd(2026, 1, 15),
            )
        }
        .insert(&pool)
        .await;

        let totals = crate::Payees::totals(
            crate::TransactionScope::Account(account_id),
            lib_core::Date::ymd(2026, 1, 1),
            lib_core::Date::ymd(2026, 1, 31),
            &pool,
        )
        .await
        .unwrap();

        assert!(
            totals.is_empty(),
            "the other Account's Transaction must not count"
        );
    }
}
