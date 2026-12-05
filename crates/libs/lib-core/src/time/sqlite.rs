//! The stored text (ADR-0066): `sqlx` `Type`/`Encode`/`Decode` on SQLite for [`Date`] and
//! [`Timestamp`], following `Money`. A day is `YYYY-MM-DD`. An instant is written as its `Display`,
//! `YYYY-MM-DDTHH:MM:SS.sssZ`, the schema's own default form, and read from that or the previous
//! library's `…+00:00` form with any fraction, truncated to the millisecond, so rows written before
//! the move need no migration.

use super::{Date, Timestamp};

impl sqlx::Type<sqlx::Sqlite> for Date {
    fn type_info() -> sqlx::sqlite::SqliteTypeInfo {
        <String as sqlx::Type<sqlx::Sqlite>>::type_info()
    }

    fn compatible(ty: &sqlx::sqlite::SqliteTypeInfo) -> bool {
        <String as sqlx::Type<sqlx::Sqlite>>::compatible(ty)
    }
}

impl<'r> sqlx::Decode<'r, sqlx::Sqlite> for Date {
    fn decode(value: sqlx::sqlite::SqliteValueRef<'r>) -> Result<Self, sqlx::error::BoxDynError> {
        let text = <&str as sqlx::Decode<sqlx::Sqlite>>::decode(value)?;
        Ok(text.parse()?)
    }
}

impl<'q> sqlx::Encode<'q, sqlx::Sqlite> for Date {
    fn encode_by_ref(
        &self,
        buf: &mut <sqlx::Sqlite as sqlx::Database>::ArgumentBuffer<'q>,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        <String as sqlx::Encode<'q, sqlx::Sqlite>>::encode(self.to_string(), buf)
    }
}

impl sqlx::Type<sqlx::Sqlite> for Timestamp {
    fn type_info() -> sqlx::sqlite::SqliteTypeInfo {
        <String as sqlx::Type<sqlx::Sqlite>>::type_info()
    }

    fn compatible(ty: &sqlx::sqlite::SqliteTypeInfo) -> bool {
        <String as sqlx::Type<sqlx::Sqlite>>::compatible(ty)
    }
}

impl<'r> sqlx::Decode<'r, sqlx::Sqlite> for Timestamp {
    fn decode(value: sqlx::sqlite::SqliteValueRef<'r>) -> Result<Self, sqlx::error::BoxDynError> {
        let text = <&str as sqlx::Decode<sqlx::Sqlite>>::decode(value)?;
        Ok(text.parse()?)
    }
}

impl<'q> sqlx::Encode<'q, sqlx::Sqlite> for Timestamp {
    fn encode_by_ref(
        &self,
        buf: &mut <sqlx::Sqlite as sqlx::Database>::ArgumentBuffer<'q>,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        <String as sqlx::Encode<'q, sqlx::Sqlite>>::encode(self.to_string(), buf)
    }
}

#[cfg(test)]
mod tests {
    use sqlx::SqlitePool;

    use super::*;
    use crate::time::TimeOfDay;

    async fn table(pool: &SqlitePool) {
        sqlx::query("CREATE TABLE stamps (id INTEGER PRIMARY KEY, day TEXT, at TEXT)")
            .execute(pool)
            .await
            .unwrap();
    }

    async fn raw(pool: &SqlitePool, day: Option<&str>, at: Option<&str>) -> i64 {
        sqlx::query("INSERT INTO stamps (day, at) VALUES (?, ?)")
            .bind(day)
            .bind(at)
            .execute(pool)
            .await
            .unwrap()
            .last_insert_rowid()
    }

    #[sqlx::test]
    async fn a_date_reads_from_iso_text(pool: SqlitePool) {
        table(&pool).await;
        let id = raw(&pool, Some("2024-02-29"), None).await;
        let day: Date = sqlx::query_scalar("SELECT day FROM stamps WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(day, Date::ymd(2024, 2, 29));
    }

    #[sqlx::test]
    async fn a_date_writes_iso_text(pool: SqlitePool) {
        table(&pool).await;
        let id = sqlx::query("INSERT INTO stamps (day) VALUES (?)")
            .bind(Date::ymd(2024, 3, 9))
            .execute(&pool)
            .await
            .unwrap()
            .last_insert_rowid();
        let text: String = sqlx::query_scalar("SELECT day FROM stamps WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(text, "2024-03-09");
    }

    #[sqlx::test]
    async fn a_timestamp_reads_every_stored_form_truncated_to_the_millisecond(pool: SqlitePool) {
        table(&pool).await;
        let cases = [
            ("2024-03-09T01:02:03Z", 0),
            ("2024-03-09T01:02:03.000Z", 0),
            ("2024-03-09T01:02:03.123Z", 123_000_000),
            ("2024-03-09T01:02:03+00:00", 0),
            ("2024-03-09T01:02:03.123+00:00", 123_000_000),
            ("2024-03-09T01:02:03.123456+00:00", 123_000_000),
            ("2024-03-09T01:02:03.123456789+00:00", 123_000_000),
        ];
        let whole = Timestamp::at(Date::ymd(2024, 3, 9), TimeOfDay::hms(1, 2, 3));
        for (text, nanos) in cases {
            let id = raw(&pool, None, Some(text)).await;
            let at: Timestamp = sqlx::query_scalar("SELECT at FROM stamps WHERE id = ?")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(at.unix_seconds(), whole.unix_seconds(), "{text}");
            assert_eq!(at.subsec_nanos(), nanos, "{text}");
        }
    }

    #[sqlx::test]
    async fn a_timestamp_writes_fixed_width_millis_text(pool: SqlitePool) {
        table(&pool).await;
        let at: Timestamp = "2024-03-09T11:02:03.5+10:00".parse().unwrap();
        let id = sqlx::query("INSERT INTO stamps (at) VALUES (?)")
            .bind(at)
            .execute(&pool)
            .await
            .unwrap()
            .last_insert_rowid();
        let text: String = sqlx::query_scalar("SELECT at FROM stamps WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(text, "2024-03-09T01:02:03.500Z");
        let back: Timestamp = sqlx::query_scalar("SELECT at FROM stamps WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(back, at);
    }

    #[sqlx::test]
    async fn a_nanosecond_instant_reads_back_equal_to_the_one_written(pool: SqlitePool) {
        table(&pool).await;
        let instants = [
            std::time::UNIX_EPOCH + std::time::Duration::new(1_796_000_000, 123_456_789),
            std::time::UNIX_EPOCH + std::time::Duration::new(1_796_000_000, 999_999_999),
            std::time::UNIX_EPOCH - std::time::Duration::new(86_400, 1),
        ];
        for system in instants {
            let at = Timestamp::from(system);
            let id = sqlx::query("INSERT INTO stamps (at) VALUES (?)")
                .bind(at)
                .execute(&pool)
                .await
                .unwrap()
                .last_insert_rowid();
            let back: Timestamp = sqlx::query_scalar("SELECT at FROM stamps WHERE id = ?")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(back, at, "{system:?}");
        }
    }

    #[sqlx::test]
    async fn a_timestamp_writes_its_display(pool: SqlitePool) {
        table(&pool).await;
        let instants = [
            Timestamp::at(Date::ymd(2024, 3, 9), TimeOfDay::hms(1, 2, 3)),
            "2024-03-09T01:02:03.456Z".parse().unwrap(),
            "1969-07-20T20:17:40.250Z".parse().unwrap(),
        ];
        for at in instants {
            let id = sqlx::query("INSERT INTO stamps (at) VALUES (?)")
                .bind(at)
                .execute(&pool)
                .await
                .unwrap()
                .last_insert_rowid();
            let text: String = sqlx::query_scalar("SELECT at FROM stamps WHERE id = ?")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
            assert_eq!(text, at.to_string());
        }
        assert_eq!(
            Timestamp::at(Date::ymd(2024, 3, 9), TimeOfDay::hms(1, 2, 3)).to_string(),
            "2024-03-09T01:02:03.000Z"
        );
        assert_eq!(
            "1969-07-20T20:17:40.250Z"
                .parse::<Timestamp>()
                .unwrap()
                .to_string(),
            "1969-07-20T20:17:40.250Z"
        );
    }

    #[sqlx::test]
    async fn bad_text_fails_to_decode(pool: SqlitePool) {
        table(&pool).await;
        let id = raw(&pool, Some("2024-02-30"), Some("2024-03-09T01:02:03")).await;
        let day = sqlx::query_scalar::<_, Date>("SELECT day FROM stamps WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await;
        assert!(day.is_err());
        let at = sqlx::query_scalar::<_, Timestamp>("SELECT at FROM stamps WHERE id = ?")
            .bind(id)
            .fetch_one(&pool)
            .await;
        assert!(at.is_err());
    }
}
