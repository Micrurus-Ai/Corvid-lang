//! Formatting a `Decimal` amount in a currency and locale.

use crate::currency::Currency;
use crate::error::CurrencyError;
use crate::locale::Locale;
use crate::table::{System, SPACING, SYMBOL, TABLE};
use corvid_decimal::Decimal;

/// `amount` in `currency`, written the way `locale` writes money:
/// `$1,234.50` in en-US, `1.234,50 €` in de-DE. An amount with fewer
/// fractional digits than the currency shows is padded; one with more
/// is an error, because formatting never rounds.
pub fn format(amount: &Decimal, currency: Currency, locale: &Locale) -> Result<String, CurrencyError> {
    let digits = currency.minor_digits();
    if amount.scale() > digits {
        return Err(CurrencyError::TooManyDigits { amount: amount.to_string(), code: currency.to_string(), digits });
    }
    let shown = usize::from(digits);
    // A `Decimal` prints as a sign, digits, and a point and digits where it has any.
    let text = amount.to_string();
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(unsigned) => (true, unsigned),
        None => (false, text.as_str()),
    };
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let (style, symbol) = locale.section().written(currency.letters());
    let system = locale.digits();
    let digit = |ascii: u8| system.digits[usize::from(ascii - b'0')];

    let mut out = String::new();
    let (prefix, suffix) = if negative { (&style.negative_prefix, &style.negative_suffix) } else { (&style.positive_prefix, &style.positive_suffix) };
    push_affix(&mut out, prefix, symbol, system);
    let grouped = style.primary > 0 && whole.len() >= style.primary + style.minimum;
    for (index, ascii) in whole.bytes().enumerate() {
        // A mark stands before the last group and before each group ahead of it.
        let left = whole.len() - index;
        if grouped && index > 0 && left >= style.primary && (left - style.primary) % style.secondary == 0 {
            out.push_str(&style.group);
        }
        out.push(digit(ascii));
    }
    if shown > 0 {
        out.push_str(&style.decimal);
        out.extend(fraction.bytes().map(digit));
        out.extend(std::iter::repeat(system.digits[0]).take(shown - fraction.len()));
    }
    push_affix(&mut out, suffix, symbol, system);
    Ok(out)
}

/// What stands before or after the digits: the table's text, with the
/// currency's symbol and CLDR's spacing put in their places.
fn push_affix(out: &mut String, affix: &str, symbol: &str, system: &System) {
    for c in affix.chars() {
        match c {
            SYMBOL => out.push_str(symbol),
            SPACING if system.spacing => out.push_str(&TABLE.spacing),
            SPACING => {}
            other => out.push(other),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formatted(amount: &str, code: &str, tag: &str) -> Result<String, CurrencyError> {
        format(&Decimal::parse(amount).unwrap(), Currency::parse(code).unwrap(), &Locale::parse(tag).unwrap())
    }

    #[test]
    fn each_locale_writes_money_its_own_way() {
        assert_eq!(formatted("1234.5", "USD", "en-US").unwrap(), "$1,234.50");
        assert_eq!(formatted("1234.5", "EUR", "de-DE").unwrap(), "1.234,50\u{a0}€");
        assert_eq!(formatted("1234.50", "CHF", "fr-CH").unwrap(), "1'234.50\u{a0}CHF");
        assert_eq!(formatted("1234.50", "EUR", "de-AT").unwrap(), "€\u{a0}1.234,50");
        assert_eq!(formatted("1234", "JPY", "ja-JP").unwrap(), "￥1,234");
        assert_eq!(formatted("-12.5", "USD", "en-US").unwrap(), "-$12.50");
        assert_eq!(formatted("1.250", "KWD", "en-US").unwrap(), "KWD\u{a0}1.250");
    }

    #[test]
    fn a_currency_is_written_as_the_locale_writes_it() {
        // By its code where the locale has no symbol for it, with a space beside the letters.
        assert_eq!(formatted("1234567.50", "USD", "it-IT").unwrap(), "1.234.567,50\u{a0}USD");
        assert_eq!(formatted("1234567", "JPY", "fr-FR").unwrap(), "1\u{202f}234\u{202f}567\u{a0}JPY");
        assert_eq!(formatted("1234567.50", "USD", "es-MX").unwrap(), "USD\u{a0}1,234,567.50");
        // By the pattern CLDR gives one currency.
        assert_eq!(formatted("1234567.50", "EUR", "en-DE").unwrap(), "€1,234,567.50");
        assert_eq!(formatted("1234567.50", "USD", "en-DE").unwrap(), "1.234.567,50\u{a0}US$");
        // With the marks CLDR gives one currency.
        assert_eq!(formatted("1234.50", "PTE", "pt-PT").unwrap(), "1234$50\u{a0}\u{200b}");
    }

    #[test]
    fn digits_are_grouped_as_the_locale_groups_them() {
        assert_eq!(formatted("1234567.50", "INR", "hi-IN").unwrap(), "₹12,34,567.50");
        assert_eq!(formatted("1234.50", "EUR", "es-ES").unwrap(), "1234,50\u{a0}€", "Spanish groups from five digits");
        assert_eq!(formatted("12345.50", "EUR", "es-ES").unwrap(), "12.345,50\u{a0}€");
        assert_eq!(formatted("123", "JPY", "en-US").unwrap(), "¥123");
        assert_eq!(formatted("0.5", "USD", "en-US").unwrap(), "$0.50");
        assert_eq!(formatted("1000", "USD", "en-US").unwrap(), "$1,000.00");
        assert_eq!(formatted("1234.50", "USD", "en-US-u-nu-thai").unwrap(), "$๑,๒๓๔.๕๐");
    }

    #[test]
    fn formatting_never_rounds() {
        assert_eq!(
            formatted("1.005", "USD", "en-US"),
            Err(CurrencyError::TooManyDigits { amount: "1.005".into(), code: "USD".into(), digits: 2 })
        );
        let error = formatted("1234.5", "JPY", "ja-JP").unwrap_err().to_string();
        assert!(error.contains("round_half_even(0)"), "{error}");
    }
}
