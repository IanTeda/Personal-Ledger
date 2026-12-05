//! Expected outputs for the formatting API in each shipped Locale.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration test crate: a failed setup should fail the test"
)]

use std::str::FromStr;

use bigdecimal::BigDecimal;
use lib_core::{Date, DateStyle, Money, TimeOfDay, UnitKind};
use lib_locale::format::{
    Amount, AmountStyle, Unit, format_amount, format_count, format_date, format_log_time,
    format_money, format_month, format_month_day, format_month_name, format_number, format_time,
    format_time_minutes, format_year_month, parse_positive_amount, upper,
};
use lib_locale::{Locale, with_locale};

fn money(text: &str) -> Money {
    Money::from_str(text).expect("test amount parses")
}

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::ymd(year, month, day)
}

fn fiat(amount: &str, code: &str, decimal_places: u32, locale: Locale) -> String {
    with_locale(locale, || {
        format_money(
            &money(amount),
            &Unit::new(code, &UnitKind::Currency, decimal_places),
        )
    })
}

#[test]
fn counts_group_without_fraction_digits_in_every_locale() {
    for locale in [Locale::EnUs, Locale::EnGb, Locale::EnAu, Locale::EnXa] {
        with_locale(locale, || {
            assert_eq!(format_count(0), "0");
            assert_eq!(format_count(999), "999");
            assert_eq!(format_count(1_680), "1,680");
            assert_eq!(format_count(1_234_567), "1,234,567");
        });
    }
}

#[test]
fn numbers_group_and_round_in_every_locale() {
    for locale in [Locale::EnUs, Locale::EnGb, Locale::EnAu] {
        with_locale(locale, || {
            assert_eq!(format_number(&money("1234567.891"), 2), "1,234,567.89");
            assert_eq!(format_number(&money("1234.5"), 2), "1,234.50");
            assert_eq!(format_number(&money("999"), 0), "999");
            assert_eq!(format_number(&money("-1234.5"), 2), "-1,234.50");
        });
    }
}

#[test]
fn rounding_is_half_away_from_zero_and_never_negative_zero() {
    with_locale(Locale::EnUs, || {
        assert_eq!(format_number(&money("2.345"), 2), "2.35");
        assert_eq!(format_number(&money("-2.345"), 2), "-2.35");
        assert_eq!(format_number(&money("0.5"), 0), "1");
        assert_eq!(format_number(&money("-0.004"), 2), "0.00");
    });
}

#[test]
fn a_typed_amount_must_be_a_positive_decimal() {
    assert_eq!(parse_positive_amount(" 12.50 "), Some(money("12.50")));
    for text in ["", "0", "-3", "abc"] {
        assert_eq!(parse_positive_amount(text), None, "{text:?}");
    }
}

fn amount(text: &str, style: AmountStyle) -> Amount {
    format_amount(&money(text), style)
}

fn negative(text: &str) -> Amount {
    Amount {
        text: text.to_string(),
        is_negative: true,
    }
}

fn not_negative(text: &str) -> Amount {
    Amount {
        text: text.to_string(),
        is_negative: false,
    }
}

#[test]
fn a_negative_amount_carries_a_real_minus_in_every_locale() {
    for locale in [Locale::EnUs, Locale::EnGb, Locale::EnAu, Locale::EnXa] {
        with_locale(locale, || {
            assert_eq!(
                amount("-1234567.89", AmountStyle::own()),
                negative("\u{2212}1,234,567.89")
            );
            assert_eq!(
                amount("-18402.55", AmountStyle::fixed(2)),
                negative("\u{2212}18,402.55")
            );
            assert_eq!(
                amount("-86.40", AmountStyle::own().with_plus()),
                negative("\u{2212}86.40")
            );
            assert_eq!(
                amount("1234.5", AmountStyle::fixed(2)),
                not_negative("1,234.50")
            );
        });
    }
}

#[test]
fn an_amount_that_rounds_to_zero_is_never_negative_in_every_locale() {
    for locale in [Locale::EnUs, Locale::EnGb, Locale::EnAu, Locale::EnXa] {
        with_locale(locale, || {
            assert_eq!(
                amount("-0.004", AmountStyle::fixed(2)),
                not_negative("0.00")
            );
            assert_eq!(amount("-0.00", AmountStyle::fixed(2)), not_negative("0.00"));
            assert_eq!(amount("-0.00", AmountStyle::own()), not_negative("0.00"));
            assert_eq!(amount("-0.4", AmountStyle::fixed(0)), not_negative("0"));
            assert_eq!(
                amount("-0.00", AmountStyle::own().with_plus()),
                not_negative("0.00")
            );
        });
    }
}

#[test]
fn a_plus_marks_only_positive_non_zero_amounts() {
    for locale in [Locale::EnUs, Locale::EnGb, Locale::EnAu] {
        with_locale(locale, || {
            let signed = AmountStyle::own().with_plus();
            assert_eq!(amount("4210.00", signed), not_negative("+4,210.00"));
            assert_eq!(amount("0.00", signed), not_negative("0.00"));
            assert_eq!(
                amount("4210.00", AmountStyle::own()),
                not_negative("4,210.00")
            );
            assert_eq!(
                amount("0.004", AmountStyle::fixed(2).with_plus()),
                not_negative("0.00")
            );
        });
    }
}

#[test]
fn amount_places_are_fixed_own_or_natural() {
    for locale in [Locale::EnUs, Locale::EnGb, Locale::EnAu] {
        with_locale(locale, || {
            assert_eq!(amount("412.48", AmountStyle::fixed(4)).text, "412.4800");
            assert_eq!(amount("0.184", AmountStyle::fixed(8)).text, "0.18400000");
            assert_eq!(amount("12480.40", AmountStyle::fixed(0)).text, "12,480");
            assert_eq!(amount("0.4120", AmountStyle::own()).text, "0.4120");
            assert_eq!(amount("1240", AmountStyle::own()).text, "1,240");
            assert_eq!(amount("0.00", AmountStyle::own()).text, "0.00");
            assert_eq!(amount("142100", AmountStyle::natural()).text, "142,100");
            assert_eq!(amount("12480.4", AmountStyle::natural()).text, "12,480.40");
        });
    }
}

#[test]
fn amounts_stay_exact_beyond_f64() {
    with_locale(Locale::EnUs, || {
        assert_eq!(
            format_number(&money("123456789012345678901234567890.12"), 2),
            "123,456,789,012,345,678,901,234,567,890.12"
        );
        // `Display` for this value is scientific notation, which ICU4X cannot parse.
        let huge = Money(BigDecimal::new(1.into(), -30));
        assert_eq!(
            format_number(&huge, 0),
            "1,000,000,000,000,000,000,000,000,000,000"
        );
    });
}

#[test]
fn fiat_amounts_follow_the_locale_and_disambiguate() {
    assert_eq!(fiat("1234.5", "AUD", 2, Locale::EnAu), "$1,234.50");
    assert_eq!(fiat("1234.5", "AUD", 2, Locale::EnUs), "A$1,234.50");
    assert_eq!(fiat("1234.5", "AUD", 2, Locale::EnGb), "A$1,234.50");
    assert_eq!(fiat("1234.5", "USD", 2, Locale::EnUs), "$1,234.50");
    assert_eq!(fiat("1234.5", "USD", 2, Locale::EnAu), "US$1,234.50");
    assert_eq!(fiat("1234.5", "GBP", 2, Locale::EnGb), "£1,234.50");
    assert_eq!(fiat("-1234.5", "AUD", 2, Locale::EnAu), "-$1,234.50");
}

#[test]
fn the_unit_decides_the_fraction_digits() {
    assert_eq!(fiat("1234.5", "JPY", 0, Locale::EnUs), "¥1,235");
    // A fiat currency's own CLDR digits (two for AUD) win over a Unit configured with more.
    assert_eq!(fiat("1234.5", "AUD", 3, Locale::EnAu), "$1,234.50");
    // A non-fiat Unit's digits are used as configured.
    with_locale(Locale::EnAu, || {
        let gold = Unit::new("XAU", &UnitKind::Commodity, 3);
        assert_eq!(format_money(&money("2.5"), &gold), "2.500 XAU");
    });
}

#[test]
fn non_fiat_units_place_the_code_through_a_message() {
    with_locale(Locale::EnAu, || {
        let btc = Unit::new("BTC", &UnitKind::Crypto, 8);
        assert_eq!(format_money(&money("1234.5"), &btc), "1,234.50000000 BTC");
        let aapl = Unit::new("AAPL", &UnitKind::Equity, 3);
        assert_eq!(format_money(&money("-0.005"), &aapl), "-0.005 AAPL");
    });
}

#[test]
fn a_fiat_code_with_no_currency_falls_back_to_a_quantity() {
    with_locale(Locale::EnUs, || {
        let odd = Unit::new("NOT-A-CODE", &UnitKind::Currency, 2);
        assert_eq!(format_money(&money("5"), &odd), "5.00 NOT-A-CODE");
    });
}

#[test]
fn dates_follow_the_locale_and_style() {
    let day = date(2026, 9, 3);
    let cases = [
        (Locale::EnUs, "9/3/26", "Sep 3, 2026", "September 3, 2026"),
        (
            Locale::EnGb,
            "03/09/2026",
            "3 Sept 2026",
            "3 September 2026",
        ),
        (Locale::EnAu, "3/9/26", "3 Sept 2026", "3 September 2026"),
    ];
    for (locale, short, medium, long) in cases {
        with_locale(locale, || {
            assert_eq!(
                format_date(day, Some(DateStyle::Short)),
                short,
                "{locale} short"
            );
            assert_eq!(
                format_date(day, Some(DateStyle::Medium)),
                medium,
                "{locale} medium"
            );
            assert_eq!(
                format_date(day, Some(DateStyle::Long)),
                long,
                "{locale} long"
            );
            assert_eq!(
                format_date(day, Some(DateStyle::Iso)),
                "2026-09-03",
                "{locale} iso"
            );
            assert_eq!(format_date(day, None), medium, "{locale} default");
        });
    }
}

#[test]
fn en_xa_formats_as_en_us() {
    with_locale(Locale::EnXa, || {
        assert_eq!(
            format_date(date(2026, 9, 3), Some(DateStyle::Short)),
            "9/3/26"
        );
        assert_eq!(format_number(&money("1234.5"), 2), "1,234.50");
        assert_eq!(upper("net position"), "NET POSITION");
    });
}

#[test]
fn upper_uses_full_unicode_casing() {
    with_locale(Locale::EnAu, || {
        assert_eq!(upper("Straße"), "STRASSE");
        assert_eq!(upper("Net position"), "NET POSITION");
    });
}

#[test]
fn months_are_named_by_the_locale() {
    with_locale(Locale::EnAu, || {
        assert_eq!(format_month(9), "Sept");
        assert_eq!(format_month(4), "Apr");
        assert_eq!(format_year_month(2025, 3), "Mar 2025");
    });
    with_locale(Locale::EnUs, || {
        assert_eq!(format_month(9), "Sep");
        assert_eq!(format_year_month(2025, 9), "Sep 2025");
    });
    with_locale(Locale::EnXa, || assert_eq!(format_month(9), "Sep"));
}

#[test]
fn month_names_are_full_in_the_locale() {
    with_locale(Locale::EnAu, || {
        assert_eq!(format_month_name(9), "September");
        assert_eq!(format_month_name(13), "13");
    });
    with_locale(Locale::EnUs, || {
        assert_eq!(format_month_name(9), "September")
    });
}

#[test]
fn a_bad_month_falls_back_rather_than_panicking() {
    with_locale(Locale::EnAu, || {
        assert_eq!(format_month(13), "13");
        assert_eq!(format_year_month(2025, 13), "2025-13");
    });
}

#[test]
fn a_month_and_day_follow_the_locale_order() {
    with_locale(Locale::EnAu, || {
        assert_eq!(format_month_day(date(2026, 9, 12)), "12 Sept")
    });
    with_locale(Locale::EnUs, || {
        assert_eq!(format_month_day(date(2026, 9, 12)), "Sep 12")
    });
    with_locale(Locale::EnGb, || {
        assert_eq!(format_month_day(date(2026, 1, 5)), "5 Jan")
    });
}

#[test]
fn a_time_shows_seconds_in_the_locale_clock() {
    let time = TimeOfDay::hms(15, 4, 5);
    with_locale(Locale::EnAu, || {
        assert_eq!(format_time(time), "3:04:05\u{202f}pm")
    });
    with_locale(Locale::EnUs, || {
        assert_eq!(format_time(time), "3:04:05\u{202f}PM")
    });
    with_locale(Locale::EnGb, || assert_eq!(format_time(time), "15:04:05"));
}

#[test]
fn a_log_time_is_the_fixed_24_hour_column_in_every_locale() {
    for locale in [Locale::EnAu, Locale::EnUs, Locale::EnGb] {
        with_locale(locale, || {
            assert_eq!(
                format_log_time(TimeOfDay::hms(15, 4, 5)).to_string(),
                "15:04:05"
            );
            assert_eq!(
                format_log_time(TimeOfDay::hms(0, 0, 9)).to_string(),
                "00:00:09"
            );
        });
    }
}

#[test]
fn a_time_in_minutes_drops_the_seconds_in_the_locale_clock() {
    let time = TimeOfDay::hms(15, 4, 5);
    with_locale(Locale::EnAu, || {
        assert_eq!(format_time_minutes(time), "3:04\u{202f}pm")
    });
    with_locale(Locale::EnGb, || {
        assert_eq!(format_time_minutes(time), "15:04")
    });
}
