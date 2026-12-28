//! `Currency`: an ISO 4217 currency CLDR names.

use crate::error::CurrencyError;
use crate::table::{Code, TABLE};
use std::fmt;

/// An ISO 4217 currency, such as `EUR`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Currency {
    letters: Code,
}

impl Currency {
    /// Accepts an uppercase ISO 4217 code that CLDR names. A currency
    /// CLDR has no name for is refused rather than formatted with a
    /// guessed symbol.
    pub fn parse(code: &str) -> Result<Currency, CurrencyError> {
        let unknown = || CurrencyError::UnknownCurrency { code: code.to_string() };
        let letters: Code = code.as_bytes().try_into().map_err(|_| unknown())?;
        if !letters.iter().all(u8::is_ascii_uppercase) || !TABLE.has_currency(&letters) {
            return Err(unknown());
        }
        Ok(Currency { letters })
    }

    /// Corvid's `text.parse_currency()`: trims whitespace and on
    /// failure says what an ISO 4217 code looks like. Both tiers call
    /// this, so they return the same `Err`.
    pub fn parse_user_text(text: &str) -> Result<Currency, String> {
        Currency::parse(text.trim()).map_err(|error| error.to_string())
    }

    pub fn code(&self) -> &str {
        std::str::from_utf8(&self.letters).expect("validated ASCII letters")
    }

    pub(crate) fn letters(&self) -> &Code {
        &self.letters
    }

    /// The digits after the point the currency shows: 2 for USD, 0 for
    /// JPY, 3 for KWD.
    pub fn minor_digits(&self) -> u8 {
        TABLE.fraction_digits(&self.letters)
    }
}

impl fmt::Display for Currency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_text_is_trimmed_and_its_error_names_the_code() {
        assert_eq!(Currency::parse_user_text(" EUR ").unwrap().code(), "EUR");
        assert_eq!(Currency::parse_user_text("EURO").unwrap_err(), "`EURO` is not an ISO 4217 currency code, such as USD or EUR");
    }

    #[test]
    fn known_codes_parse_with_their_minor_digits() {
        assert_eq!(Currency::parse("USD").unwrap().minor_digits(), 2);
        assert_eq!(Currency::parse("JPY").unwrap().minor_digits(), 0);
        assert_eq!(Currency::parse("KWD").unwrap().minor_digits(), 3);
        assert_eq!(Currency::parse("EUR").unwrap().to_string(), "EUR");
    }

    #[test]
    fn unknown_codes_are_refused() {
        for code in ["XYZ", "usd", "US", "EURO", "", "ÉU"] {
            assert_eq!(Currency::parse(code), Err(CurrencyError::UnknownCurrency { code: code.into() }), "{code}");
        }
    }
}
