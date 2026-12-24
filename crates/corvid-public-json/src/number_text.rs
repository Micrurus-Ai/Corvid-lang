//! What the text of a number says, read exactly: whether the number is
//! whole, whether an `Int` holds it, and how it was written.
//!
//! The text is read as decimal digits, never through a float, so
//! `1.00000000000000001` is a fraction, `1e-500` is not zero, and
//! `18446744073709551617` is that whole number, too large for an `Int`.
//! A JSON body's number and a query's or a form's text are read here
//! alike, so a value is told the same thing however it was sent.

/// How a number was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// Digits alone: `12`, `-3`.
    Plain,
    /// With a decimal point and no exponent: `12.0`, `1.5`.
    WithAPoint,
    /// With an exponent, with or without a point: `1e2`, `1.5E-3`.
    WithAnExponent,
}

/// What a number's text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberText {
    /// A whole number an `Int` holds, and how it was written. `2.0` and
    /// `1e2` are whole numbers too, written another way.
    Whole(i64, Written),
    /// A whole number too large or too small for an `Int`.
    WholeOutOfRange,
    /// A number with a fraction: `1.5`, `1e-500`, `1.00000000000000001`.
    Fraction,
    /// Not the text of a number.
    NotANumber,
}

/// The most digits a whole number an `Int` holds has.
const MOST_INT_DIGITS: i128 = 19;

/// `text` with its one leading `+` taken off, the sign a person writes
/// before a number; `None` when a second sign follows it (`++7`, `+-7`),
/// which is not a number. Text with no `+` is given back as it is. Every
/// reading of a number's text, a whole number's and a `Float`'s, takes
/// the sign through this one step
/// (docs/proposals/text-never-reads-as-nan-or-infinity.md).
pub fn without_a_leading_plus(text: &str) -> Option<&str> {
    match text.strip_prefix('+') {
        Some(unsigned) if unsigned.starts_with(['+', '-']) => None,
        Some(unsigned) => Some(unsigned),
        None => Some(text),
    }
}

/// What `text` is, read as `[+|-]digits[.digits][(e|E)[+|-]digits]`.
/// Leading zeros are allowed, as a query's `007` is the number 7.
pub fn read(text: &str) -> NumberText {
    let Some(text) = without_a_leading_plus(text) else {
        return NumberText::NotANumber;
    };
    let (negative, unsigned) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (mantissa, exponent) = match unsigned.find(['e', 'E']) {
        Some(at) => (&unsigned[..at], Some(&unsigned[at + 1..])),
        None => (unsigned, None),
    };
    let (whole, fraction) = match mantissa.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (mantissa, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(whole) || fraction.is_some_and(|fraction| !digits(fraction)) {
        return NumberText::NotANumber;
    }
    let written = match (exponent.is_some(), fraction.is_some()) {
        (true, _) => Written::WithAnExponent,
        (false, true) => Written::WithAPoint,
        (false, false) => Written::Plain,
    };
    let exponent = match exponent {
        None => 0,
        Some(exponent) => match exponent_value(exponent) {
            Some(value) => value,
            None => return NumberText::NotANumber,
        },
    };
    // The number is `0.d1 d2 d3 ...` times ten to the power `point`: the
    // digits before `point` are its whole part.
    let all: Vec<u8> = whole.bytes().chain(fraction.unwrap_or("").bytes()).map(|byte| byte - b'0').collect();
    let point = whole.len() as i128 + exponent;
    let (Some(first), Some(last)) = (all.iter().position(|&d| d != 0), all.iter().rposition(|&d| d != 0)) else {
        // Zero, however it was written: `0`, `-0.0`, `0e5`.
        return NumberText::Whole(0, written);
    };
    if last as i128 + 1 > point {
        return NumberText::Fraction;
    }
    if point - first as i128 > MOST_INT_DIGITS {
        return NumberText::WholeOutOfRange;
    }
    let mut value: i128 = 0;
    for at in first as i128..point {
        value = value * 10 + i128::from(all.get(at as usize).copied().unwrap_or(0));
    }
    if negative {
        value = -value;
    }
    match i64::try_from(value) {
        Ok(value) => NumberText::Whole(value, written),
        Err(_) => NumberText::WholeOutOfRange,
    }
}

/// What a `Float` reads a number's text as.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FloatText {
    /// A number a `Float` holds, rounded to the nearest one as a `Float`
    /// rounds: `0.1`, `1e-320`, and zero however it is written.
    Holds(f64),
    /// A number too large for a `Float`, which would read as an infinity:
    /// `1e400`.
    TooLarge,
    /// A number that is not zero but is too near zero for a `Float`, which
    /// would read as zero: `1e-500`, `-2e-324`.
    TooNearZero,
    /// Not the text of a number: `two`, `inf`, `nan`, `++5`.
    NotANumber,
}

/// What a `Float` reads `text` as: every reading of outside text into a
/// `Float` (a query, a form, a path, a flag, `parse_float`, an answer to
/// `ask`) calls this one. One leading `+` is a sign; a second sign, and
/// words such as `inf` or `nan`, are not a number, so text never reads as
/// NaN or an infinity (docs/proposals/text-never-reads-as-nan-or-infinity.md).
/// Whether a number that reads as zero was zero is decided from its
/// digits, never from the float, which is the very thing that lost it
/// (docs/proposals/a-float-too-small-to-hold-is-refused.md).
pub fn float(text: &str) -> FloatText {
    let Some(text) = without_a_leading_plus(text) else {
        return FloatText::NotANumber;
    };
    if !text.bytes().any(|byte| byte.is_ascii_digit()) {
        return FloatText::NotANumber;
    }
    let Ok(value) = text.parse::<f64>() else {
        return FloatText::NotANumber;
    };
    if value.is_infinite() {
        return FloatText::TooLarge;
    }
    let mantissa = text.split(['e', 'E']).next().unwrap_or(text);
    if value == 0.0 && mantissa.bytes().any(|byte| (b'1'..=b'9').contains(&byte)) {
        return FloatText::TooNearZero;
    }
    FloatText::Holds(value)
}

/// The exponent written as `[+|-]digits`, held within a bound past which
/// every exponent reads alike: a number's digits are far fewer than it.
fn exponent_value(text: &str) -> Option<i128> {
    const BOUND: i128 = 1_000_000_000_000_000_000;
    let (negative, digits) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let mut value: i128 = 0;
    for byte in digits.bytes() {
        value = (value * 10 + i128::from(byte - b'0')).min(BOUND);
    }
    Some(if negative { -value } else { value })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_number_is_read_as_one_however_it_was_written() {
        assert_eq!(read("2"), NumberText::Whole(2, Written::Plain));
        assert_eq!(read("007"), NumberText::Whole(7, Written::Plain));
        assert_eq!(read("2.0"), NumberText::Whole(2, Written::WithAPoint));
        assert_eq!(read("2.000"), NumberText::Whole(2, Written::WithAPoint));
        assert_eq!(read("-0.0"), NumberText::Whole(0, Written::WithAPoint));
        assert_eq!(read("-0"), NumberText::Whole(0, Written::Plain));
        assert_eq!(read("1e2"), NumberText::Whole(100, Written::WithAnExponent));
        assert_eq!(read("1.5E+1"), NumberText::Whole(15, Written::WithAnExponent));
        assert_eq!(read("1500e-2"), NumberText::Whole(15, Written::WithAnExponent));
        assert_eq!(read("0e999999999999999999999"), NumberText::Whole(0, Written::WithAnExponent));
        assert_eq!(read("9223372036854775807"), NumberText::Whole(i64::MAX, Written::Plain));
        assert_eq!(read("-9223372036854775808"), NumberText::Whole(i64::MIN, Written::Plain));
        // Past 2^53 a float holds no longer every whole number; the text does.
        assert_eq!(read("9007199254740993.0"), NumberText::Whole(9_007_199_254_740_993, Written::WithAPoint));
    }

    #[test]
    fn a_fraction_is_never_read_as_a_whole_number() {
        for fraction in ["1.5", "1.00000000000000001", "1e-500", "-0.5", "0.000001", "15e-1", "1.05e1"] {
            assert_eq!(read(fraction), NumberText::Fraction, "`{fraction}`");
        }
    }

    #[test]
    fn a_whole_number_an_int_cannot_hold_is_out_of_range() {
        for large in ["9223372036854775808", "-9223372036854775809", "18446744073709551617", "9999999999999999999999999999999999999", "1e19", "1e999999999999999999999", "99999999999999999999.0"] {
            assert_eq!(read(large), NumberText::WholeOutOfRange, "`{large}`");
        }
    }

    #[test]
    fn a_float_refuses_a_number_that_is_not_zero_but_reads_as_zero() {
        let long = format!("0.{}1", "0".repeat(400));
        for near_zero in ["1e-500", "-1e-500", "2e-324", "0.1e-400", long.as_str()] {
            assert_eq!(float(near_zero), FloatText::TooNearZero, "`{near_zero}`");
        }
    }

    #[test]
    fn a_float_holds_zero_however_it_is_written_and_rounds_the_rest() {
        for zero in ["0", "-0", "0.0", "-0.0", "0e5", "0.000", "0e-999", "00"] {
            assert_eq!(float(zero), FloatText::Holds(0.0), "`{zero}`");
        }
        // The smallest number above zero, which `3e-324` rounds to, and
        // a subnormal, held rounded.
        assert_eq!(float("5e-324"), FloatText::Holds(f64::from_bits(1)));
        assert_eq!(float("3e-324"), FloatText::Holds(f64::from_bits(1)));
        assert_eq!(float("1e-320"), FloatText::Holds(1e-320));
        assert_eq!(float("0.1"), FloatText::Holds(0.1));
        assert_eq!(float("1.5e308"), FloatText::Holds(1.5e308));
        assert_eq!(float("-2.5"), FloatText::Holds(-2.5));
    }

    #[test]
    fn a_float_refuses_a_number_too_large_and_text_that_is_not_a_number() {
        for large in ["1e400", "-1e400", "1.8e308"] {
            assert_eq!(float(large), FloatText::TooLarge, "`{large}`");
        }
        for text in ["", "two", "inf", "-inf", "+inf", "infinity", "-Infinity", "INF", "nan", "NaN", "-nan", "+nan", "1e", "1.2.3", " 5"] {
            assert_eq!(float(text), FloatText::NotANumber, "`{text}`");
        }
    }

    /// One leading `+` is a number's sign, as a person writes it
    /// (docs/proposals/text-never-reads-as-nan-or-infinity.md); a second
    /// sign, or a `+` with nothing a number after it, is not a number.
    #[test]
    fn a_float_takes_one_leading_plus() {
        assert_eq!(float("+5"), FloatText::Holds(5.0));
        assert_eq!(float("+2.5"), FloatText::Holds(2.5));
        assert_eq!(float("+.5"), FloatText::Holds(0.5));
        assert_eq!(float("+0"), FloatText::Holds(0.0));
        assert_eq!(float("+1e-320"), FloatText::Holds(1e-320));
        assert_eq!(float("+1e400"), FloatText::TooLarge);
        assert_eq!(float("+1e-500"), FloatText::TooNearZero);
        for text in ["+", "++5", "+-5", "-+5", "+ 5", "+inf", "+nan"] {
            assert_eq!(float(text), FloatText::NotANumber, "`{text}`");
        }
    }

    #[test]
    fn text_that_is_not_a_number_is_said_to_be_none() {
        for text in ["", "-", "two", "5.", ".5", "1e", "1e+", "1.2.3", " 5", "0x10", "1_000"] {
            assert_eq!(read(text), NumberText::NotANumber, "`{text}`");
        }
    }

    /// A whole number takes one leading `+` as a `Float` does, through the
    /// same step (docs/proposals/text-never-reads-as-nan-or-infinity.md);
    /// a second sign, or a `+` alone, is not a number.
    #[test]
    fn a_whole_number_takes_one_leading_plus() {
        assert_eq!(read("+7"), NumberText::Whole(7, Written::Plain));
        assert_eq!(read("+7.0"), NumberText::Whole(7, Written::WithAPoint));
        assert_eq!(read("+1e2"), NumberText::Whole(100, Written::WithAnExponent));
        assert_eq!(read("+0"), NumberText::Whole(0, Written::Plain));
        assert_eq!(read("+1.5"), NumberText::Fraction);
        for text in ["+", "++7", "+-7", "-+7", "+ 7"] {
            assert_eq!(read(text), NumberText::NotANumber, "`{text}`");
        }
    }
}
