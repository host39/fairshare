/// An ISO 4217 currency. `exponent` is how many digits its minor unit has.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Currency {
    pub code: &'static str,
    pub name: &'static str,
    pub symbol: &'static str,
    pub exponent: u32,
}

const fn currency(
    code: &'static str,
    name: &'static str,
    symbol: &'static str,
    exponent: u32,
) -> Currency {
    Currency {
        code,
        name,
        symbol,
        exponent,
    }
}

/// Every supported currency, sorted by code. `spec/vectors.json` lists the same ones for the apps.
pub const CURRENCIES: &[Currency] = &[
    currency("AED", "UAE Dirham", "AED", 2),
    currency("ARS", "Argentine Peso", "$", 2),
    currency("AUD", "Australian Dollar", "A$", 2),
    currency("BDT", "Bangladeshi Taka", "৳", 2),
    currency("BGN", "Bulgarian Lev", "BGN", 2),
    currency("BHD", "Bahraini Dinar", "BD", 3),
    currency("BRL", "Brazilian Real", "R$", 2),
    currency("CAD", "Canadian Dollar", "C$", 2),
    currency("CHF", "Swiss Franc", "CHF", 2),
    currency("CLP", "Chilean Peso", "$", 0),
    currency("CNY", "Chinese Yuan", "¥", 2),
    currency("COP", "Colombian Peso", "$", 2),
    currency("CZK", "Czech Koruna", "CZK", 2),
    currency("DKK", "Danish Krone", "kr", 2),
    currency("EGP", "Egyptian Pound", "E£", 2),
    currency("EUR", "Euro", "€", 2),
    currency("GBP", "British Pound", "£", 2),
    currency("HKD", "Hong Kong Dollar", "HK$", 2),
    currency("HUF", "Hungarian Forint", "Ft", 2),
    currency("IDR", "Indonesian Rupiah", "Rp", 2),
    currency("ILS", "Israeli New Shekel", "₪", 2),
    currency("INR", "Indian Rupee", "₹", 2),
    currency("ISK", "Icelandic Krona", "kr", 0),
    currency("JOD", "Jordanian Dinar", "JD", 3),
    currency("JPY", "Japanese Yen", "¥", 0),
    currency("KES", "Kenyan Shilling", "KSh", 2),
    currency("KRW", "South Korean Won", "₩", 0),
    currency("KWD", "Kuwaiti Dinar", "KD", 3),
    currency("LKR", "Sri Lankan Rupee", "Rs", 2),
    currency("MAD", "Moroccan Dirham", "MAD", 2),
    currency("MXN", "Mexican Peso", "MX$", 2),
    currency("MYR", "Malaysian Ringgit", "RM", 2),
    currency("NGN", "Nigerian Naira", "₦", 2),
    currency("NOK", "Norwegian Krone", "kr", 2),
    currency("NPR", "Nepalese Rupee", "Rs", 2),
    currency("NZD", "New Zealand Dollar", "NZ$", 2),
    currency("OMR", "Omani Rial", "OMR", 3),
    currency("PEN", "Peruvian Sol", "S/", 2),
    currency("PHP", "Philippine Peso", "₱", 2),
    currency("PKR", "Pakistani Rupee", "Rs", 2),
    currency("PLN", "Polish Zloty", "PLN", 2),
    currency("QAR", "Qatari Riyal", "QR", 2),
    currency("RON", "Romanian Leu", "lei", 2),
    currency("SAR", "Saudi Riyal", "SR", 2),
    currency("SEK", "Swedish Krona", "kr", 2),
    currency("SGD", "Singapore Dollar", "S$", 2),
    currency("THB", "Thai Baht", "฿", 2),
    currency("TRY", "Turkish Lira", "₺", 2),
    currency("TWD", "New Taiwan Dollar", "NT$", 2),
    currency("UAH", "Ukrainian Hryvnia", "₴", 2),
    currency("USD", "US Dollar", "$", 2),
    currency("VND", "Vietnamese Dong", "₫", 0),
    currency("ZAR", "South African Rand", "R", 2),
];

/// The currency of `code`, in any case and with surrounding space.
pub fn lookup(code: &str) -> Option<&'static Currency> {
    let code = code.trim().to_uppercase();
    CURRENCIES
        .binary_search_by(|currency| currency.code.cmp(&code))
        .ok()
        .map(|index| &CURRENCIES[index])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_every_currency() {
        assert_eq!(CURRENCIES.len(), 53);
        for currency in CURRENCIES {
            assert_eq!(lookup(currency.code), Some(currency));
        }
        assert_eq!(lookup(" eur ").map(|found| found.symbol), Some("€"));
        assert_eq!(lookup("XXX"), None);
    }
}
