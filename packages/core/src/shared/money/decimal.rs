/// The longest split value: a sign, the 13 digits of the largest total, a point and four decimals.
const LENGTH: usize = 20;
/// Decimals a split value may have, and the scale [`Decimal`] keeps them at.
const PLACES: usize = 4;
const SCALE: i128 = 10_000;

/// An exact split value such as `60`, `-3.5` or `.25`, with at most four decimals.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Decimal(i128);

impl Decimal {
    pub const HUNDRED: Self = Self(100 * SCALE);

    /// Reads a plain decimal. Exponents, fractions, separators and other bases are refused, as in
    /// the apps' own ledger.
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() > LENGTH {
            return None;
        }
        let (negative, whole, fraction) = digits(text)?;
        let fraction = fraction.trim_end_matches('0');
        if fraction.len() > PLACES {
            return None;
        }
        let value = format!("{whole}{fraction:0<PLACES$}")
            .parse::<i128>()
            .ok()?;
        Some(Self(if negative { -value } else { value }))
    }

    /// The value in ten-thousandths, a weight for `allocate`.
    pub fn scaled(self) -> i128 {
        self.0
    }

    /// The value when it is a whole number.
    pub fn whole(self) -> Option<i64> {
        (self.0 % SCALE == 0)
            .then(|| i64::try_from(self.0 / SCALE).ok())
            .flatten()
    }
}

/// The sign, whole digits and decimals of a plain decimal number.
fn digits(text: &str) -> Option<(bool, &str, &str)> {
    let (negative, rest) = match text.as_bytes().first()? {
        b'-' => (true, &text[1..]),
        b'+' => (false, &text[1..]),
        _ => (false, text),
    };
    let (whole, fraction) = rest.split_once('.').unwrap_or((rest, ""));
    let plain = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    let some = !(whole.is_empty() && fraction.is_empty());
    (some && plain(whole) && plain(fraction)).then_some((negative, whole, fraction))
}

/// A stored split value written the way every client can parse, with the same decimals: `.5` is
/// `0.5`, `+2` is `2` and `05` is `5`.
pub fn tidy(value: &str) -> String {
    let Some((negative, whole, fraction)) = digits(value) else {
        return value.to_owned();
    };
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let zero = whole == "0" && fraction.bytes().all(|byte| byte == b'0');
    let sign = if negative && !zero { "-" } else { "" };
    let point = if fraction.is_empty() { "" } else { "." };
    format!("{sign}{whole}{point}{fraction}")
}

/// Turns a decimal such as `12.5` or `1,234.50` into minor units, rounding half away from zero.
/// `None` when it is not a plain decimal or is beyond `max`.
pub fn minor_units(text: &str, exponent: u32, max: i64) -> Option<i64> {
    let text = text.trim().replace(',', "");
    let (negative, whole, fraction) = digits(&text)?;
    let places = usize::try_from(exponent).ok()?;
    let whole = whole.trim_start_matches('0');
    if whole.len() > 18 {
        return None;
    }
    let kept = fraction.get(..places).unwrap_or(fraction);
    let up = fraction
        .as_bytes()
        .get(places)
        .is_some_and(|digit| *digit >= b'5');
    let value = format!("0{whole}{kept:0<places$}").parse::<i128>().ok()? + i128::from(up);
    let value = i64::try_from(if negative { -value } else { value }).ok()?;
    (value.abs() <= max).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_plain_decimals() {
        for (text, scaled) in [
            ("60", 600_000),
            ("-3.5", -35_000),
            ("+5", 50_000),
            ("1.", 10_000),
            (".25", 2_500),
            ("33.3333", 333_333),
            ("1.50000", 15_000),
        ] {
            assert_eq!(Decimal::parse(text), Some(Decimal(scaled)), "{text}");
        }
        assert!(Decimal::parse(&"9".repeat(LENGTH)).is_some());
        for text in [
            "",
            " 5",
            "0x10",
            "1_000",
            "1e3",
            "1/2",
            ".",
            "+",
            "1.23456",
            "\u{feff}5",
        ] {
            assert_eq!(Decimal::parse(text), None, "{text}");
        }
        assert_eq!(Decimal::parse(&"9".repeat(LENGTH + 1)), None);
    }

    #[test]
    fn tidies_values() {
        for (value, expected) in [
            (".5", "0.5"),
            ("1.", "1"),
            ("+2", "2"),
            ("05", "5"),
            ("-0.50", "-0.50"),
            ("-0", "0"),
            ("33.3333", "33.3333"),
        ] {
            assert_eq!(tidy(value), expected);
        }
    }

    #[test]
    fn rounds_to_minor_units() {
        let max = 1_000_000_000_000;
        for (text, exponent, expected) in [
            ("12.5", 2, Some(1250)),
            ("1,234.505", 2, Some(123_451)),
            ("-0.005", 2, Some(-1)),
            ("12.4", 0, Some(12)),
            ("1.2345", 3, Some(1235)),
            ("1e3", 2, None),
            ("", 2, None),
            ("99999999999999", 2, None),
        ] {
            assert_eq!(minor_units(text, exponent, max), expected, "{text}");
        }
    }
}
