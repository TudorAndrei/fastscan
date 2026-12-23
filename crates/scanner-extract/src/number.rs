//! Locale-aware money and decimal numbers.
//!
//! Receipts print amounts as `1.234,56` (ro, de, fr, es, it), `1,234.56`
//! (en), `1'234.56` (CHF) or `1234,56`. A money amount always has exactly
//! two decimals, so the last `.` or `,` followed by two digits is the
//! decimal separator and the other separator groups thousands. Amounts are
//! stored as integer minor units, so sums are exact.

use std::fmt;
use std::str::FromStr;

/// An amount of money with two decimals, stored in minor units (cents).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(into = "String", try_from = "String")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(type = "string"))]
pub struct Money(i64);

/// A non-negative decimal number with up to three decimals, such as a
/// quantity (`0.345` kg) or a tax rate (`5.5` %), stored in thousandths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(into = "String", try_from = "String")
)]
#[cfg_attr(feature = "ts", derive(tsify::Tsify), tsify(type = "string"))]
pub struct Decimal(i64);

/// Error for a string that is not a canonical number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseNumberError;

impl fmt::Display for ParseNumberError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a valid number")
    }
}

impl std::error::Error for ParseNumberError {}

impl Money {
    /// Creates an amount from minor units (cents).
    #[must_use]
    pub const fn from_minor(minor: i64) -> Self {
        Self(minor)
    }

    /// The amount in minor units (cents).
    #[must_use]
    pub const fn minor(self) -> i64 {
        self.0
    }

    /// Parses an amount as printed on a receipt.
    ///
    /// Accepts a leading or trailing minus, a currency symbol or code of up
    /// to four characters before or after the number (`€12,50`, `12.50 A`
    /// is two tokens, `12,50A`), and thousands groups. Returns `None` for
    /// text that is not an amount with exactly two decimals.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (core, negative) = strip_affixes(text)?;
        let minor = parse_grouped(core, 2)?;
        Some(Self(if negative {
            minor.checked_neg()?
        } else {
            minor
        }))
    }

    /// `self * quantity`, rounded half away from zero to whole cents.
    #[must_use]
    pub fn times(self, quantity: Decimal) -> Option<Self> {
        let product = i128::from(self.0).checked_mul(i128::from(quantity.0))?;
        let half = if product < 0 { -500 } else { 500 };
        let rounded = product.checked_add(half)?.checked_div(1000)?;
        i64::try_from(rounded).ok().map(Self)
    }

    /// The absolute difference in cents.
    #[must_use]
    pub const fn distance(self, other: Self) -> u64 {
        self.0.abs_diff(other.0)
    }
}

impl Decimal {
    /// Creates a number from thousandths.
    #[must_use]
    pub const fn from_thousandths(thousandths: i64) -> Self {
        Self(thousandths)
    }

    /// The number in thousandths.
    #[must_use]
    pub const fn thousandths(self) -> i64 {
        self.0
    }

    /// Parses a quantity or rate: digits with at most one `.` or `,` and up
    /// to three decimals (`2`, `2,000`, `0.345`, `5,5`). A trailing `%` is
    /// ignored. Grouped thousands are not accepted.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim().trim_end_matches('%');
        let (int, frac) = match text.find(['.', ',']) {
            Some(i) => {
                let (int, rest) = text.split_at(i);
                (int, rest.get(1..)?)
            }
            None => (text, ""),
        };
        if int.is_empty() || int.len() > 6 || frac.len() > 3 {
            return None;
        }
        let int = digits(int)?;
        let mut thousandths = int.checked_mul(1000)?;
        let mut scale = 100_i64;
        for c in frac.chars() {
            let d = i64::from(c.to_digit(10)?);
            thousandths = thousandths.checked_add(d.checked_mul(scale)?)?;
            scale = scale.checked_div(10)?;
        }
        Some(Self(thousandths))
    }

    /// `rate` percent of `base`, rounded to whole cents.
    #[must_use]
    pub fn percent_of(self, base: Money) -> Option<Money> {
        let product = i128::from(base.0).checked_mul(i128::from(self.0))?;
        let rounded = product.checked_add(50_000)?.checked_div(100_000)?;
        i64::try_from(rounded).ok().map(Money)
    }

    /// The tax at `self` percent that a gross amount (tax included)
    /// contains, rounded to whole cents.
    #[must_use]
    pub fn included_in(self, gross: Money) -> Option<Money> {
        let divisor = i128::from(self.0).checked_add(100_000)?;
        if divisor <= 0 {
            return None;
        }
        let product = i128::from(gross.0).checked_mul(i128::from(self.0))?;
        let rounded = product
            .checked_add(divisor.checked_div(2)?)?
            .checked_div(divisor)?;
        i64::try_from(rounded).ok().map(Money)
    }
}

/// Parses ASCII digits into a non-negative integer.
fn digits(text: &str) -> Option<i64> {
    if text.is_empty() {
        return None;
    }
    text.chars().try_fold(0_i64, |acc, c| {
        acc.checked_mul(10)?.checked_add(i64::from(c.to_digit(10)?))
    })
}

/// Removes a sign and a short currency affix. Returns the digits part and
/// whether the number is negative.
fn strip_affixes(text: &str) -> Option<(&str, bool)> {
    let text = text.trim();
    let is_core = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | '\'' | '-');
    let start = text.find(is_core)?;
    let end = text.rfind(|c: char| c.is_ascii_digit() || c == '-')?;
    let (prefix, rest) = text.split_at(start);
    let core_len = end.checked_sub(start)?.checked_add(1)?;
    let (core, suffix) = rest.split_at(core_len.min(rest.len()));
    let affix_ok = |a: &str| a.chars().count() <= 4 && !a.chars().any(|c| c.is_ascii_digit());
    if !affix_ok(prefix) || !affix_ok(suffix.trim_start_matches(['*', '.'])) {
        return None;
    }
    let (core, leading) = core.strip_prefix('-').map_or((core, false), |c| (c, true));
    let (core, trailing) = core.strip_suffix('-').map_or((core, false), |c| (c, true));
    if leading && trailing {
        return None;
    }
    Some((core, leading || trailing))
}

/// Parses `digits[sep group]*[dec fraction]` with exactly `scale` fraction
/// digits. Returns the value in units of `10^-scale`.
fn parse_grouped(core: &str, scale: usize) -> Option<i64> {
    let dec = core.rfind(['.', ','])?;
    let (int, frac) = core.split_at(dec);
    let frac = frac.get(1..)?;
    if frac.len() != scale || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let dec_sep = core.get(dec..)?.chars().next()?;
    let mut value = 0_i64;
    let groups: Vec<&str> = int.split(['.', ',', '\'']).collect();
    let (first, others) = groups.split_first()?;
    if others.is_empty() {
        if first.len() > 12 {
            return None;
        }
    } else {
        // Every thousands separator is the same character and differs from
        // the decimal separator; groups after the first have three digits.
        let mut seps = int.chars().filter(|c| matches!(c, '.' | ',' | '\''));
        let sep = seps.next()?;
        if sep == dec_sep || seps.any(|c| c != sep) {
            return None;
        }
        if first.is_empty() || first.len() > 3 || others.iter().any(|g| g.len() != 3) {
            return None;
        }
    }
    for group in &groups {
        let width = u32::try_from(group.len()).ok()?;
        value = value
            .checked_mul(10_i64.checked_pow(width)?)?
            .checked_add(digits(group)?)?;
    }
    let width = u32::try_from(scale).ok()?;
    value
        .checked_mul(10_i64.checked_pow(width)?)?
        .checked_add(digits(frac)?)
}

impl fmt::Display for Money {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        write!(
            f,
            "{sign}{}.{:02}",
            abs.checked_div(100).unwrap_or_default(),
            abs.checked_rem(100).unwrap_or_default()
        )
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let abs = self.0.unsigned_abs();
        let int = abs.checked_div(1000).unwrap_or_default();
        let frac = abs.checked_rem(1000).unwrap_or_default();
        if frac == 0 {
            return write!(f, "{sign}{int}");
        }
        let frac = format!("{frac:03}");
        write!(f, "{sign}{int}.{}", frac.trim_end_matches('0'))
    }
}

/// Parses the canonical form written by `Display`: `-1234.56`.
impl FromStr for Money {
    type Err = ParseNumberError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (negative, body) = s.strip_prefix('-').map_or((false, s), |b| (true, b));
        let (int, frac) = body.split_once('.').ok_or(ParseNumberError)?;
        if frac.len() != 2 || int.len() > 15 {
            return Err(ParseNumberError);
        }
        let minor = digits(int)
            .and_then(|i| i.checked_mul(100))
            .and_then(|i| i.checked_add(digits(frac)?))
            .and_then(|i| if negative { i.checked_neg() } else { Some(i) })
            .ok_or(ParseNumberError)?;
        Ok(Self(minor))
    }
}

/// Parses the canonical form written by `Display`: `12`, `0.345`, `-1.5`.
impl FromStr for Decimal {
    type Err = ParseNumberError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (negative, body) = s.strip_prefix('-').map_or((false, s), |b| (true, b));
        if body.contains(',') {
            return Err(ParseNumberError);
        }
        let value = Self::parse(body)
            .and_then(|v| {
                if negative {
                    v.0.checked_neg()
                } else {
                    Some(v.0)
                }
            })
            .ok_or(ParseNumberError)?;
        Ok(Self(value))
    }
}

impl From<Money> for String {
    fn from(value: Money) -> Self {
        value.to_string()
    }
}

impl From<Decimal> for String {
    fn from(value: Decimal) -> Self {
        value.to_string()
    }
}

impl TryFrom<String> for Money {
    type Error = ParseNumberError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

impl TryFrom<String> for Decimal {
    type Error = ParseNumberError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse()
    }
}

#[cfg(test)]
#[expect(
    clippy::arithmetic_side_effects,
    reason = "test fixtures use small numbers"
)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn parses_money_in_every_locale_format() {
        let cases = [
            ("1.234,56", Some(123_456)),
            ("1,234.56", Some(123_456)),
            ("1'234.56", Some(123_456)),
            ("1 234,56", None),
            ("1234,56", Some(123_456)),
            ("12.50", Some(1250)),
            ("0,99", Some(99)),
            ("€12,50", Some(1250)),
            ("12,50A", Some(1250)),
            ("12,50€", Some(1250)),
            ("$3.10", Some(310)),
            ("-2,00", Some(-200)),
            ("2,00-", Some(-200)),
            ("1.234.567,00", Some(123_456_700)),
        ];
        for (text, minor) in cases {
            assert_eq!(Money::parse(text).map(Money::minor), minor, "{text}");
        }
    }

    #[test]
    fn rejects_text_that_is_not_an_amount() {
        for text in [
            "12",
            "12,5",
            "1.234",
            "12.34.56",
            "1,234,56",
            "RO12345678",
            "12:30",
            "2026",
            "1.23,456",
            "abc",
            "",
            "-",
            "12,345.6",
        ] {
            assert_eq!(Money::parse(text), None, "{text}");
        }
    }

    #[test]
    fn parses_quantities_and_rates() {
        let cases = [
            ("2", 2000),
            ("2,000", 2000),
            ("0.345", 345),
            ("5,5", 5500),
            ("19%", 19_000),
            ("19,00%", 19_000),
        ];
        for (text, thousandths) in cases {
            assert_eq!(
                Decimal::parse(text).map(Decimal::thousandths),
                Some(thousandths)
            );
        }
        assert_eq!(Decimal::parse("1.2345"), None);
        assert_eq!(Decimal::parse("x"), None);
    }

    #[test]
    fn multiplies_and_takes_percentages_in_whole_cents() {
        let unit = Money::from_minor(333);
        assert_eq!(
            unit.times(Decimal::from_thousandths(3000)),
            Some(Money::from_minor(999))
        );
        assert_eq!(
            unit.times(Decimal::from_thousandths(500)),
            Some(Money::from_minor(167))
        );
        let rate = Decimal::from_thousandths(19_000);
        assert_eq!(
            rate.percent_of(Money::from_minor(10_000)),
            Some(Money::from_minor(1900))
        );
    }

    #[test]
    fn displays_canonical_forms() {
        assert_eq!(Money::from_minor(-1205).to_string(), "-12.05");
        assert_eq!(Decimal::from_thousandths(5500).to_string(), "5.5");
        assert_eq!(Decimal::from_thousandths(2000).to_string(), "2");
    }

    /// Formats `minor` the way a receipt in `locale` prints it.
    fn printed(minor: i64, decimal: char, group: Option<char>) -> String {
        let int = (minor / 100).to_string();
        let mut grouped = String::new();
        for (i, c) in int.chars().enumerate() {
            if let Some(g) = group
                && i > 0
                && (int.len() - i).is_multiple_of(3)
            {
                grouped.push(g);
            }
            grouped.push(c);
        }
        format!("{grouped}{decimal}{:02}", minor % 100)
    }

    proptest! {
        #[test]
        fn money_round_trips_through_every_format(
            minor in 0_i64..1_000_000_000_000,
            format in prop::sample::select(vec![
                ('.', Some(',')),
                (',', Some('.')),
                ('.', Some('\'')),
                (',', None),
                ('.', None),
            ]),
        ) {
            let text = printed(minor, format.0, format.1);
            prop_assert_eq!(Money::parse(&text), Some(Money::from_minor(minor)));
            let canonical = Money::from_minor(minor).to_string();
            prop_assert_eq!(canonical.parse::<Money>(), Ok(Money::from_minor(minor)));
        }

        #[test]
        fn money_parse_never_panics(text in "\\PC{0,24}") {
            let _ = Money::parse(&text);
            let _ = Decimal::parse(&text);
            let _ = text.parse::<Money>();
        }

        #[test]
        fn decimal_display_round_trips(thousandths in 0_i64..1_000_000_000) {
            let value = Decimal::from_thousandths(thousandths);
            prop_assert_eq!(value.to_string().parse::<Decimal>(), Ok(value));
        }
    }
}
