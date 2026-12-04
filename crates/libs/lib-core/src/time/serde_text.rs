//! `serde` for [`Date`] and [`Timestamp`]: the same text `chrono` wrote, through each type's
//! `Display` and `FromStr`, so anything persisted or sent keeps its shape across the move.

use std::fmt;
use std::marker::PhantomData;
use std::str::FromStr;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{Date, Timestamp};

impl Serialize for Date {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Date {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(TextVisitor::<Date>(PhantomData, "an ISO YYYY-MM-DD date"))
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_str(TextVisitor::<Timestamp>(
            PhantomData,
            "an RFC 3339 timestamp",
        ))
    }
}

/// Reads a borrowed or owned string through `T`'s `FromStr`.
struct TextVisitor<T>(PhantomData<T>, &'static str);

impl<T> Visitor<'_> for TextVisitor<T>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.1)
    }

    fn visit_str<E: de::Error>(self, text: &str) -> Result<T, E> {
        text.parse().map_err(E::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::TimeOfDay;

    #[test]
    fn a_date_serialises_as_iso_text() {
        let day = Date::ymd(2024, 3, 9);
        assert_eq!(serde_json::to_string(&day).unwrap(), r#""2024-03-09""#);
        assert_eq!(
            serde_json::from_str::<Date>(r#""2024-03-09""#).unwrap(),
            day
        );
    }

    #[test]
    fn a_timestamp_serialises_as_chrono_did() {
        let whole = Timestamp::at(Date::ymd(2024, 3, 9), TimeOfDay::hms(1, 2, 3));
        assert_eq!(
            serde_json::to_string(&whole).unwrap(),
            r#""2024-03-09T01:02:03Z""#
        );
        let millis: Timestamp = "2024-03-09T01:02:03.120Z".parse().unwrap();
        assert_eq!(
            serde_json::to_string(&millis).unwrap(),
            r#""2024-03-09T01:02:03.120Z""#
        );
        let micros: Timestamp = "2024-03-09T01:02:03.000001Z".parse().unwrap();
        assert_eq!(
            serde_json::to_string(&micros).unwrap(),
            r#""2024-03-09T01:02:03.000001Z""#
        );
        let nanos: Timestamp = "2024-03-09T01:02:03.000000001Z".parse().unwrap();
        assert_eq!(
            serde_json::to_string(&nanos).unwrap(),
            r#""2024-03-09T01:02:03.000000001Z""#
        );
    }

    #[test]
    fn a_timestamp_deserialises_from_chrono_text() {
        assert_eq!(
            serde_json::from_str::<Timestamp>(r#""2024-03-09T01:02:03Z""#).unwrap(),
            Timestamp::at(Date::ymd(2024, 3, 9), TimeOfDay::hms(1, 2, 3))
        );
    }

    #[test]
    fn deserialising_refuses_bad_text() {
        assert!(serde_json::from_str::<Date>(r#""2024-02-30""#).is_err());
        assert!(serde_json::from_str::<Timestamp>(r#""2024-02-03""#).is_err());
        assert!(serde_json::from_str::<Date>("20240203").is_err());
    }

    #[cfg(feature = "chrono-compat")]
    #[test]
    fn the_text_matches_chronos_own() {
        for text in [
            "2024-03-09T01:02:03Z",
            "2024-03-09T01:02:03.120Z",
            "2024-03-09T01:02:03.000001Z",
            "2024-03-09T01:02:03.000000001Z",
        ] {
            let ours: Timestamp = text.parse().unwrap();
            let theirs: chrono::DateTime<chrono::Utc> = ours.into();
            assert_eq!(
                serde_json::to_string(&ours).unwrap(),
                serde_json::to_string(&theirs).unwrap()
            );
        }
        let day = Date::ymd(2024, 3, 9);
        let theirs: chrono::NaiveDate = day.into();
        assert_eq!(
            serde_json::to_string(&day).unwrap(),
            serde_json::to_string(&theirs).unwrap()
        );
    }
}
