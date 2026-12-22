use crate::shared::money::currency::lookup;

/// An amount for people, for example `€1,234.50`.
pub fn format(amount: i64, code: &str) -> String {
    let (sign, whole, fraction) = parts(amount, code);
    let symbol = lookup(code).map_or_else(|| format!("{code} "), |found| found.symbol.to_owned());
    let mut grouped = String::with_capacity(whole.len() * 2);
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{sign}{symbol}{}", join(&grouped, &fraction))
}

/// An amount as a bare decimal for files, for example `-1234.50`.
pub fn plain(amount: i64, code: &str) -> String {
    let (sign, whole, fraction) = parts(amount, code);
    format!("{sign}{}", join(&whole, &fraction))
}

fn parts(amount: i64, code: &str) -> (&'static str, String, String) {
    let places = lookup(code).map_or(2, |found| found.exponent as usize);
    let sign = if amount < 0 { "-" } else { "" };
    let mut whole = format!("{:0>width$}", amount.unsigned_abs(), width = places + 1);
    let fraction = whole.split_off(whole.len() - places);
    (sign, whole, fraction)
}

fn join(whole: &str, fraction: &str) -> String {
    if fraction.is_empty() {
        whole.to_owned()
    } else {
        format!("{whole}.{fraction}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_amounts() {
        for (amount, code, people, file) in [
            (1250, "EUR", "€12.50", "12.50"),
            (-123_456_789, "USD", "-$1,234,567.89", "-1234567.89"),
            (5, "USD", "$0.05", "0.05"),
            (1500, "JPY", "¥1,500", "1500"),
            (1234, "KWD", "KD1.234", "1.234"),
            (100, "XXX", "XXX 1.00", "1.00"),
        ] {
            assert_eq!(format(amount, code), people);
            assert_eq!(plain(amount, code), file);
        }
    }
}
