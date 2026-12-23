//! Calendar dates and times of day as printed on receipts.

use std::fmt;
use std::str::FromStr;

use crate::number::ParseNumberError;

/// A calendar date, written as `yyyy-mm-dd`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(into = "String", try_from = "String")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(type = "string"))]
pub struct Date {
    year: u16,
    month: u8,
    day: u8,
}

/// A time of day, written as `hh:mm` or `hh:mm:ss`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(into = "String", try_from = "String")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(type = "string"))]
pub struct Time {
    hour: u8,
    minute: u8,
    second: Option<u8>,
}

const fn is_leap(year: u16) -> bool {
    (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400)
}

const fn days_in_month(year: u16, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

impl Date {
    /// Creates a date; returns `None` if it does not exist.
    #[must_use]
    pub const fn new(year: u16, month: u8, day: u8) -> Option<Self> {
        if year < 1900 || year > 2199 || day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Some(Self { year, month, day })
    }

    /// Year.
    #[must_use]
    pub const fn year(self) -> u16 {
        self.year
    }

    /// Month, `1..=12`.
    #[must_use]
    pub const fn month(self) -> u8 {
        self.month
    }

    /// Day of the month.
    #[must_use]
    pub const fn day(self) -> u8 {
        self.day
    }

    /// Parses `dd.mm.yyyy`, `dd/mm/yyyy`, `dd-mm-yyyy`, `dd.mm.yy` and
    /// `yyyy-mm-dd` (also with `.` or `/`).
    ///
    /// The six supported languages write the day first, so `03/04/2026` is
    /// 3 April. Only when the first number cannot be a month but the second
    /// cannot be a day (`04/23/2026`) is the US month-first order used.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim_matches(|c: char| !c.is_ascii_digit());
        let sep = text.chars().find(|c| matches!(c, '.' | '/' | '-'))?;
        let parts: Vec<&str> = text.split(sep).collect();
        let [a, b, c] = parts.as_slice() else {
            return None;
        };
        let num = |s: &str, max_len: usize| -> Option<u16> {
            if s.is_empty() || s.len() > max_len {
                return None;
            }
            s.parse().ok()
        };
        if a.len() == 4 {
            let year = num(a, 4)?;
            return Self::new(
                year,
                u8::try_from(num(b, 2)?).ok()?,
                u8::try_from(num(c, 2)?).ok()?,
            );
        }
        let first = u8::try_from(num(a, 2)?).ok()?;
        let second = u8::try_from(num(b, 2)?).ok()?;
        let year = match c.len() {
            4 => num(c, 4)?,
            2 => num(c, 2)?.checked_add(2000)?,
            _ => return None,
        };
        Self::new(year, second, first).or_else(|| {
            (first <= 12 && second > 12)
                .then(|| Self::new(year, first, second))
                .flatten()
        })
    }
}

impl Time {
    /// Creates a time; returns `None` if it is out of range.
    #[must_use]
    pub const fn new(hour: u8, minute: u8, second: Option<u8>) -> Option<Self> {
        if hour > 23 || minute > 59 {
            return None;
        }
        if let Some(s) = second
            && s > 59
        {
            return None;
        }
        Some(Self {
            hour,
            minute,
            second,
        })
    }

    /// Parses `hh:mm` or `hh:mm:ss`, with one- or two-digit hours.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim_matches(|c: char| !c.is_ascii_digit());
        let parts: Vec<&str> = text.split(':').collect();
        let field = |s: &str, min_len: usize| -> Option<u8> {
            if s.len() < min_len || s.len() > 2 || !s.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            s.parse().ok()
        };
        match parts.as_slice() {
            [h, m] => Self::new(field(h, 1)?, field(m, 2)?, None),
            [h, m, s] => Self::new(field(h, 1)?, field(m, 2)?, Some(field(s, 2)?)),
            _ => None,
        }
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}:{:02}", self.hour, self.minute)?;
        if let Some(s) = self.second {
            write!(f, ":{s:02}")?;
        }
        Ok(())
    }
}

/// Parses the canonical `yyyy-mm-dd` form.
impl FromStr for Date {
    type Err = ParseNumberError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut parts = s.split('-');
        let mut next = |len: usize| {
            parts
                .next()
                .filter(|p| p.len() == len)
                .and_then(|p| p.parse::<u16>().ok())
                .ok_or(ParseNumberError)
        };
        let year = next(4)?;
        let month = u8::try_from(next(2)?).map_err(|_| ParseNumberError)?;
        let day = u8::try_from(next(2)?).map_err(|_| ParseNumberError)?;
        if parts.next().is_some() {
            return Err(ParseNumberError);
        }
        Self::new(year, month, day).ok_or(ParseNumberError)
    }
}

/// Parses `hh:mm` or `hh:mm:ss`.
impl FromStr for Time {
    type Err = ParseNumberError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
            .filter(|_| s.chars().all(|c| c.is_ascii_digit() || c == ':'))
            .ok_or(ParseNumberError)
    }
}

impl From<Date> for String {
    fn from(value: Date) -> Self {
        value.to_string()
    }
}

impl From<Time> for String {
    fn from(value: Time) -> Self {
        value.to_string()
    }
}

impl TryFrom<String> for Date {
    type Error = ParseNumberError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl TryFrom<String> for Time {
    type Error = ParseNumberError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn parses_receipt_date_formats() {
        let cases = [
            ("18.12.2026", "2026-12-18"),
            ("18/12/2026", "2026-12-18"),
            ("18-12-2026", "2026-12-18"),
            ("2026-12-18", "2026-12-18"),
            ("18.12.26", "2026-12-18"),
            ("03/04/2026", "2026-04-03"),
            ("12/23/2026", "2026-12-23"),
            ("Data:29.02.2024", "2024-02-29"),
        ];
        for (text, iso) in cases {
            assert_eq!(
                Date::parse(text).map(|d| d.to_string()).as_deref(),
                Some(iso),
                "{text}"
            );
        }
        for text in [
            "31.04.2026",
            "29.02.2025",
            "12.50",
            "1.234,56",
            "18.12.202",
            "2026",
        ] {
            assert_eq!(Date::parse(text), None, "{text}");
        }
    }

    #[test]
    fn parses_times() {
        assert_eq!(
            Time::parse("14:05").map(|t| t.to_string()).as_deref(),
            Some("14:05")
        );
        assert_eq!(
            Time::parse("9:05:07").map(|t| t.to_string()).as_deref(),
            Some("09:05:07")
        );
        assert_eq!(Time::parse("24:00"), None);
        assert_eq!(Time::parse("12:5"), None);
        assert_eq!(Time::parse("TOTAL:"), None);
    }

    proptest! {
        #[test]
        fn every_valid_date_round_trips(year in 1990_u16..2100, month in 1_u8..=12, day in 1_u8..=31) {
            if let Some(date) = Date::new(year, month, day) {
                let printed = format!("{day:02}.{month:02}.{year}");
                prop_assert_eq!(Date::parse(&printed), Some(date));
                prop_assert_eq!(date.to_string().parse::<Date>(), Ok(date));
            }
        }

        #[test]
        fn date_and_time_parse_never_panic(text in "\\PC{0,20}") {
            let _ = Date::parse(&text);
            let _ = Time::parse(&text);
            let _ = text.parse::<Date>();
        }
    }
}
