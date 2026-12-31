//! The types whose public JSON form is their exact text.
//!
//! `Decimal`, `Duration`, `Instant`, `TimeZone`, `ZonedTime`,
//! `Currency`, `Locale` and `Bytes` each cross JSON as a string in
//! their one canonical text form, the form their own crate prints and
//! parses:
//!
//! | Type | JSON | Example |
//! | --- | --- | --- |
//! | `Decimal` | the exact digits, scale kept | `"19.90"` |
//! | `Duration` | ISO 8601, no calendar units | `"PT1H30M"` |
//! | `Instant` | RFC 3339 in UTC | `"2026-07-11T08:30:00Z"` |
//! | `TimeZone` | the IANA name | `"Europe/Berlin"` |
//! | `ZonedTime` | RFC 9557 | `"2026-03-29T03:30:00+02:00[Europe/Berlin]"` |
//! | `Currency` | the ISO 4217 code | `"EUR"` |
//! | `Locale` | the canonical BCP 47 tag | `"de-DE"` |
//! | `Bytes` | base64url (RFC 4648 section 5), unpadded | `"3q2-7w"` |
//!
//! A string, not a JSON number, carries a `Decimal`, because JSON
//! numbers lose digits in JavaScript and in any decoder that goes
//! through a binary float; a number is refused with a message saying
//! so. Every layer that crosses JSON (the decoder, the encoder, tool
//! and prompt values on the interpreter, OpenAPI, prompt schemas)
//! reads this one module, so the forms cannot drift apart.

use corvid_crypto::Bytes;
use corvid_currency::{Currency, Locale};
use corvid_decimal::Decimal;
use corvid_time::{Duration, Instant, TimeZone, ZonedTime};
use corvid_types::Type;
use serde_json::{json, Value as J};

/// A parsed value of one of the text-scalar types.
#[derive(Debug, Clone, PartialEq)]
pub enum TextScalar {
    Decimal(Decimal),
    Duration(Duration),
    Instant(Instant),
    TimeZone(TimeZone),
    ZonedTime(ZonedTime),
    Currency(Currency),
    Locale(Locale),
    Bytes(Bytes),
}

impl TextScalar {
    /// The canonical text, exactly what [`parse`] reads back.
    pub fn to_text(&self) -> String {
        match self {
            TextScalar::Decimal(d) => d.to_string(),
            TextScalar::Duration(d) => d.to_string(),
            TextScalar::Instant(i) => i.to_string(),
            TextScalar::TimeZone(z) => z.to_string(),
            TextScalar::ZonedTime(z) => z.to_string(),
            TextScalar::Currency(c) => c.to_string(),
            TextScalar::Locale(l) => l.to_string(),
            TextScalar::Bytes(b) => b.to_base64_url(),
        }
    }
}

/// The names of the text-scalar types, as contracts and SDKs write them.
pub const NAMES: [&str; 8] =
    ["Decimal", "Duration", "Instant", "TimeZone", "ZonedTime", "Currency", "Locale", "Bytes"];

/// Whether a contract type name is a text scalar.
pub fn is_name(name: &str) -> bool {
    NAMES.contains(&name)
}

/// The type's name when it is a text scalar.
pub fn name(ty: &Type) -> Option<&'static str> {
    Some(match ty {
        Type::Decimal => "Decimal",
        Type::Duration => "Duration",
        Type::Instant => "Instant",
        Type::TimeZone => "TimeZone",
        Type::ZonedTime => "ZonedTime",
        Type::Currency => "Currency",
        Type::Locale => "Locale",
        Type::Bytes => "Bytes",
        _ => return None,
    })
}

/// Reads the canonical text of a text-scalar type `ty`. The error
/// says what the text is not, in the type's own words.
pub fn parse(ty: &Type, text: &str) -> Result<TextScalar, String> {
    let problem = |error: &dyn std::fmt::Display| error.to_string();
    match ty {
        Type::Decimal => Decimal::parse(text).map(TextScalar::Decimal).map_err(|e| problem(&e)),
        Type::Duration => Duration::parse(text).map(TextScalar::Duration).map_err(|e| problem(&e)),
        Type::Instant => Instant::parse(text).map(TextScalar::Instant).map_err(|e| problem(&e)),
        Type::TimeZone => TimeZone::parse(text).map(TextScalar::TimeZone).map_err(|e| problem(&e)),
        Type::ZonedTime => ZonedTime::parse(text).map(TextScalar::ZonedTime).map_err(|e| problem(&e)),
        Type::Currency => Currency::parse(text).map(TextScalar::Currency).map_err(|e| problem(&e)),
        Type::Locale => Locale::parse(text).map(TextScalar::Locale).map_err(|e| problem(&e)),
        Type::Bytes => Bytes::from_base64_url(text).map(TextScalar::Bytes),
        other => Err(format!("`{}` is not a text-scalar type", other.display_name())),
    }
}

/// How a decode error describes a JSON value that is not a string,
/// for a text scalar. A number for a `Decimal` says why it is refused,
/// naming the number as it was sent.
pub fn needs_a_string(ty: &Type, found: &J) -> String {
    match (ty, found) {
        (Type::Decimal, J::Number(_)) => format!(
            "the number {}; a Decimal is written as a string, such as \"19.99\", so no digit is lost",
            crate::sent_json::number_as_written(found)
        ),
        _ => crate::decode::json_kind(found).to_string(),
    }
}

/// The text `corvid_time::Duration::parse` reads: a sign, `PT`, then at
/// least one of hours, minutes and seconds in that order, a fraction of up
/// to nine digits on seconds only. ISO 8601's `duration` format also takes
/// days, weeks, months and years, which a Duration refuses, so the schema
/// states the narrower rule; a reader that checks it never sends what
/// Corvid refuses. Written without lookahead, which not every pattern
/// engine has, and with the sign's `-` escaped, as [`DECIMAL_PATTERN`]'s
/// is, so a client that compiles it with the `v` flag can.
pub const DURATION_PATTERN: &str =
    "^[+\\-]?PT([0-9]+H([0-9]+M)?([0-9]+(\\.[0-9]{1,9})?S)?|[0-9]+M([0-9]+(\\.[0-9]{1,9})?S)?|[0-9]+(\\.[0-9]{1,9})?S)$";

/// The shape of the text `corvid_decimal::Decimal::parse` reads: an
/// optional sign, digits, and optionally a point and digits. Not anchored:
/// a JSON Schema anchors it itself, and an HTML `pattern` is the whole of
/// what is typed already. The one copy, for the schema a client reads and
/// the field a form draws, so neither refuses what the server takes. It
/// says nothing of how many digits a `Decimal` holds; the parser does.
///
/// The `-` of the sign is written `\-`. A browser compiles an HTML
/// `pattern` with the regular expression `v` flag, in which a bare `-`
/// that is not between the two ends of a range is a syntax error; a
/// pattern that does not compile is dropped, and the field then checks
/// nothing. `[+\-]` is the same set in every dialect that reads this
/// text: a browser's, a JSON Schema validator's, and the `regex` crate's.
pub const DECIMAL_PATTERN: &str = "[+\\-]?[0-9]+(\\.[0-9]+)?";

/// [`DECIMAL_PATTERN`] for a `Decimal` held to `at_most_places(n)`: the
/// same shape, with no more than `n` digits after the point, and no point
/// when `n` is 0. With no bound on its places it is `DECIMAL_PATTERN`
/// itself. The one copy, for the field a form draws and the schema a
/// client or an assistant reads, so the browser's check is exactly the
/// shape the server's rule admits (`Refinement::admits_decimal` counts
/// the places of what the parser read). Not anchored, as that is not.
pub fn decimal_pattern(at_most_places: Option<u8>) -> String {
    let whole = DECIMAL_PATTERN.strip_suffix(ANY_PLACES).expect("the decimal pattern ends with its places");
    match at_most_places {
        None => DECIMAL_PATTERN.to_string(),
        Some(0) => whole.to_string(),
        Some(places) => format!("{whole}(\\.[0-9]{{1,{places}}})?"),
    }
}

/// The end of [`DECIMAL_PATTERN`]: a point and any number of digits.
const ANY_PLACES: &str = "(\\.[0-9]+)?";

/// The amount a `Decimal`'s schema shows as an example. A schema with a rule
/// that refuses it shows another (`refusal_words::amount_such_as`).
pub const USUAL_DECIMAL: &str = "19.99";

/// The JSON Schema for a text-scalar type by name, as OpenAPI and
/// prompt schemas publish it. `None` for any other name.
pub fn json_schema_by_name(name: &str) -> Option<J> {
    Some(match name {
        "Decimal" => json!({
            "type": "string",
            "format": "decimal",
            "pattern": format!("^{DECIMAL_PATTERN}$"),
            "description": format!("an exact decimal number written as a string, such as \"{USUAL_DECIMAL}\""),
        }),
        "Duration" => json!({
            "type": "string",
            "format": "duration",
            "pattern": DURATION_PATTERN,
            "description": "an ISO 8601 duration of hours, minutes and seconds, such as PT1H30M",
        }),
        "Instant" => json!({ "type": "string", "format": "date-time" }),
        "TimeZone" => json!({ "type": "string", "description": "an IANA time zone name, such as Europe/Berlin" }),
        "ZonedTime" => json!({
            "type": "string",
            "description": "RFC 9557 zoned time: local time, offset and IANA zone, such as 2026-03-29T03:30:00+02:00[Europe/Berlin]",
        }),
        "Currency" => json!({
            "type": "string",
            "pattern": "^[A-Z]{3}$",
            "description": "an ISO 4217 currency code, such as EUR",
        }),
        "Locale" => json!({ "type": "string", "description": "a BCP 47 locale tag, such as de-DE" }),
        // JSON Schema 2020-12's own keyword for binary data carried in a
        // string (section 8.3 of the validation vocabulary).
        "Bytes" => json!({
            "type": "string",
            "contentEncoding": "base64url",
            // `-` escaped, as in `DECIMAL_PATTERN`, for a `v`-flag client.
            "pattern": "^[A-Za-z0-9_\\-]*={0,2}$",
            "description": "bytes written as URL-safe base64 (RFC 4648 section 5) without padding, such as 3q2-7w",
        }),
        _ => return None,
    })
}

/// The JSON Schema for a text-scalar type.
pub fn json_schema(ty: &Type) -> Option<J> {
    name(ty).and_then(json_schema_by_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_form_round_trips() {
        let cases = [
            (Type::Decimal, "19.90"),
            (Type::Duration, "PT1H30M"),
            (Type::Instant, "2026-07-11T08:30:00.012Z"),
            (Type::TimeZone, "Europe/Berlin"),
            (Type::ZonedTime, "2026-03-29T03:30:00+02:00[Europe/Berlin]"),
            (Type::Currency, "EUR"),
            (Type::Locale, "de-DE"),
            (Type::Bytes, "3q2-7w"),
        ];
        for (ty, text) in cases {
            let value = parse(&ty, text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(value.to_text(), text);
            assert!(json_schema(&ty).is_some(), "{}", ty.display_name());
        }
    }

    #[test]
    fn a_decimal_number_is_refused_with_the_reason() {
        let message = needs_a_string(&Type::Decimal, &json!(19.99));
        assert!(message.contains("written as a string"), "{message}");
    }

    #[test]
    fn bytes_read_padded_base64url_and_write_it_unpadded() {
        let value = parse(&Type::Bytes, "3q2-7w==").unwrap();
        assert_eq!(value.to_text(), "3q2-7w");
        let error = parse(&Type::Bytes, "3q2+7w").unwrap_err();
        assert!(error.contains("not URL-safe base64"), "{error}");
    }

    #[test]
    fn other_types_are_not_text_scalars() {
        assert_eq!(name(&Type::Float), None);
        assert_eq!(json_schema_by_name("Float"), None);
    }
}

#[cfg(test)]
mod decimal_pattern_tests {
    use super::DECIMAL_PATTERN;

    /// The pattern and the parser agree on the shape: what one takes the
    /// other takes, a leading `+` among them. A number with too many
    /// digits has the shape and is refused by the parser alone.
    #[test]
    fn the_decimal_pattern_is_the_parsers_shape() {
        let pattern = regex::Regex::new(&format!("^{DECIMAL_PATTERN}$")).unwrap();
        for text in ["12.50", "+12.50", "-12.50", "0", "007", "1.0", "-0.5", "", ".5", "5.", "1e3", "1,000", "1_000", " 1", "1 ", "--1", "+-1", "1.2.3", "abc", "+"] {
            let parsed = corvid_decimal::Decimal::parse(text).is_ok();
            assert_eq!(pattern.is_match(text), parsed, "`{text}`: the parser says {parsed}");
        }
    }

    /// The schema a client reads carries the same pattern, anchored.
    #[test]
    fn the_schema_publishes_the_one_pattern() {
        let schema = super::json_schema_by_name("Decimal").unwrap();
        assert_eq!(schema["pattern"], format!("^{DECIMAL_PATTERN}$"));
        assert_eq!(schema["pattern"], "^[+\\-]?[0-9]+(\\.[0-9]+)?$", "the published text is this, and changes only on purpose");
    }

    /// Whether `pattern` has a `-` inside a character class that is
    /// neither escaped nor between the two ends of a range of letters or
    /// digits. With the `v` flag, which a browser compiles an HTML
    /// `pattern` with, such a `-` is a syntax error.
    fn has_a_bare_hyphen_in_a_class(pattern: &str) -> bool {
        let chars: Vec<char> = pattern.chars().collect();
        let mut in_class = false;
        let mut at = 0;
        while at < chars.len() {
            match chars[at] {
                '\\' => at += 1,
                '[' => in_class = true,
                ']' => in_class = false,
                '-' if in_class => {
                    let ends = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_alphanumeric());
                    if !(ends(chars.get(at.wrapping_sub(1))) && ends(chars.get(at + 1))) {
                        return true;
                    }
                }
                _ => {}
            }
            at += 1;
        }
        false
    }

    /// Every pattern a form's field can carry compiles as a browser
    /// compiles it. `[+-]`, which the field carried before, does not: the
    /// browser dropped the pattern and the field checked nothing. (Run
    /// through V8 with the `v` flag by hand; this holds the cause.)
    #[test]
    fn no_pattern_a_form_carries_has_a_bare_hyphen_in_a_class() {
        assert!(has_a_bare_hyphen_in_a_class("[+-]?[0-9]+"), "the check sees the mistake it is for");
        assert!(has_a_bare_hyphen_in_a_class("[-+]?[0-9]+") && !has_a_bare_hyphen_in_a_class(r"[+\-]?[0-9]+(\.[0-9]{1,2})?") && !has_a_bare_hyphen_in_a_class("[a-z0-9]-"));
        for places in [None, Some(0), Some(1), Some(2), Some(corvid_decimal::MAX_SCALE)] {
            let pattern = super::decimal_pattern(places);
            assert!(!has_a_bare_hyphen_in_a_class(&pattern), "{pattern}");
        }
    }

    /// Every pattern a published schema carries compiles in a client that
    /// compiles it as a browser does, with the `v` flag: a page's own
    /// script, or an assistant's tool that checks an answer before sending
    /// it. `Duration` and `Bytes` carried a bare `-` until 2026-12-21.
    #[test]
    fn no_pattern_a_schema_publishes_has_a_bare_hyphen_in_a_class() {
        let mut checked = 0;
        for name in ["Decimal", "Duration", "Instant", "TimeZone", "ZonedTime", "Currency", "Locale", "Bytes"] {
            let schema = crate::text_scalar::json_schema_by_name(name).expect(name);
            if let Some(pattern) = schema["pattern"].as_str() {
                assert!(!has_a_bare_hyphen_in_a_class(pattern), "{name}: {pattern}");
                checked += 1;
            }
        }
        assert_eq!(checked, 4, "Decimal, Duration, Currency and Bytes carry a pattern");
    }

    /// With a bound on its places the pattern takes exactly the text the
    /// rule admits: what the parser reads, written with no more digits
    /// after the point than the rule allows. `1.500` has three.
    #[test]
    fn the_pattern_for_a_number_of_places_is_what_the_rule_admits() {
        use super::decimal_pattern;
        assert_eq!(decimal_pattern(None), DECIMAL_PATTERN);
        assert_eq!(decimal_pattern(Some(2)), "[+\\-]?[0-9]+(\\.[0-9]{1,2})?");
        assert_eq!(decimal_pattern(Some(0)), "[+\\-]?[0-9]+");
        let texts = [
            "12.50", "12.5", "12", "+12.50", "-12.50", "0", "007", "1.0", "-0.5", "1.005", "1.500", "0.000", "1.50", "7.", ".5", "", "1e3", "1,00", " 1", "1 ", "+",
            "abc", "1.2.3", "0.1234567890123456789012345678", "0.12345678901234567890123456789",
        ];
        for places in [0, 1, 2, 3, corvid_decimal::MAX_SCALE] {
            let pattern = regex::Regex::new(&format!("^{}$", decimal_pattern(Some(places)))).unwrap();
            let rule = corvid_ast::Refinement::AtMostPlaces { places, range: None, message: None };
            for text in texts {
                let admitted = corvid_decimal::Decimal::parse(text).is_ok_and(|amount| rule.admits_decimal(&amount));
                assert_eq!(pattern.is_match(text), admitted, "`{text}` with at most {places} places: the rule says {admitted}");
            }
        }
    }
}

#[cfg(test)]
mod duration_pattern_tests {
    use super::DURATION_PATTERN;

    /// The pattern and the parser agree: what one takes the other takes.
    #[test]
    fn the_duration_pattern_is_the_parsers_rule() {
        let pattern = regex::Regex::new(DURATION_PATTERN).unwrap();
        for text in [
            "PT1H", "PT1H30M", "PT1H30M5S", "PT45M", "PT2.5S", "-PT1S", "+PT0S", "PT1H5S", "PT0.123456789S",
            "PT", "P1D", "PT1.5M", "PT1S2M", "PT0.1234567890S", "1H", "PT-1S", "PTS", "pt1h",
        ] {
            let parsed = corvid_time::Duration::parse(text).is_ok();
            assert_eq!(pattern.is_match(text), parsed, "{text}: the parser says {parsed}");
        }
    }
}
