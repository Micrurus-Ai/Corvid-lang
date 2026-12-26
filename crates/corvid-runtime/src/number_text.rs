//! How a number is written as text, in the one place both tiers read.
//!
//! The interpreter and native code each write a `Float` in two forms:
//!
//! - **As text for people** (`to_string()`, string interpolation, a
//!   result `corvid run` prints, and a value in a stop's sentence) it
//!   always shows a decimal point (`2.0`, `0.1`), the language's rule that
//!   a `Float` reads as one, and a very large or very small one is written
//!   with an exponent (`1.0e300`, `2.5e-7`). The rule is
//!   [`corvid_ast::float_arith::float_text`]'s, which every tier calls.
//! - **JSON** (a value interpolated into a prompt, an argument or result
//!   in a trace) is the JSON number text (`2.0`, `0.1`, `1e+300`), with
//!   `null` for a value JSON cannot hold.
//!
//! Native code used C's `%.17g`, which writes `0.1` as
//! `0.10000000000000001`, so a native program printed, prompted and
//! recorded different text from the interpreter. Both now use these.

/// A `Float` as text for people: `float.to_string()`, interpolation and
/// a printed result.
pub fn float_to_string(value: f64) -> String {
    corvid_ast::float_arith::float_text(value)
}

/// A `Float` as JSON number text, `null` when it is not finite.
pub fn float_json(value: f64) -> String {
    serde_json::Value::from(value).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_for_people_keeps_the_point_and_json_is_the_number() {
        assert_eq!(float_to_string(2.0), "2.0");
        assert_eq!(float_to_string(0.1), "0.1");
        assert_eq!(float_json(2.0), "2.0");
        assert_eq!(float_json(0.1), "0.1");
        assert_eq!(float_json(f64::NAN), "null");
        assert_eq!(float_to_string(0.1 + 0.2), "0.30000000000000004");
    }

    #[test]
    fn a_large_float_is_written_short_and_reads_back() {
        assert_eq!(float_to_string(1e300), "1.0e300");
        assert_eq!(crate::string::parse_float(&float_to_string(1e300)), Ok(1e300));
        assert_eq!(float_to_string(2.5e-7), "2.5e-7");
        assert_eq!(float_json(1e300), "1e+300");
    }
}
