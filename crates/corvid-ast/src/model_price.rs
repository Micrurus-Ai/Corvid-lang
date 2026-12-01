//! The names a model's price is written with (model prices MP-1), shared by
//! the `model` declaration's checker and the `corvid.toml` model catalog, so
//! the two spell a price the same way and refuse the same retired names.
//!
//! ```corvid
//! model fast:
//!     provider: openai
//!     name: "gpt-4o-mini"
//!     input_cost_per_million: $0.15
//!     output_cost_per_million: $0.60
//! ```
//!
//! A price is per million tokens, as providers publish it. The per-token
//! names it replaces are refused, never read and never ignored, so a price
//! written the old way cannot silently cost $0.

/// The price of a million prompt tokens.
pub const MODEL_INPUT_PRICE_FIELD: &str = "input_cost_per_million";
/// The price of a million completion tokens.
pub const MODEL_OUTPUT_PRICE_FIELD: &str = "output_cost_per_million";

/// The price of a million prompt tokens read from the provider's cache (AI
/// breadth B6c). Unset, a read is priced at the input price, which can only
/// over-count.
pub const MODEL_CACHE_READ_PRICE_FIELD: &str = "cache_read_cost_per_million";
/// The price of a million prompt tokens written to the provider's cache.
/// It has no default, because a provider may charge more for a write than
/// for an ordinary prompt token.
pub const MODEL_CACHE_WRITE_PRICE_FIELD: &str = "cache_write_cost_per_million";

/// The price of a million prompt tokens sent through the provider's batch
/// API (`with batch`, batch requests BR-3). Declared with the batch output
/// price or not at all; unset, a batch call is charged the ordinary price,
/// which can only over-count.
pub const MODEL_BATCH_INPUT_PRICE_FIELD: &str = "batch_input_cost_per_million";
/// The price of a million completion tokens answered through the batch API.
pub const MODEL_BATCH_OUTPUT_PRICE_FIELD: &str = "batch_output_cost_per_million";

/// Tokens a price is quoted for.
pub const TOKENS_PER_PRICE: f64 = 1_000_000.0;

/// A retired per-token price name, and the per-million name that replaces it.
pub fn retired_model_price_field(name: &str) -> Option<&'static str> {
    match name {
        "cost_per_token_in" => Some(MODEL_INPUT_PRICE_FIELD),
        "cost_per_token_out" => Some(MODEL_OUTPUT_PRICE_FIELD),
        _ => None,
    }
}

/// A dollar amount as a person writes it: `$0.15`, `$3`, `$0.000375`. Shown
/// to at most six decimal places, with trailing zeros dropped, so a converted
/// per-token price reads as the provider's published one.
pub fn format_dollars(amount: f64) -> String {
    let text = format!("{amount:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("${text}")
}

/// What to write instead of a retired per-token price of `per_token`.
pub fn retired_model_price_hint(name: &str, per_token: Option<f64>) -> Option<String> {
    let replacement = retired_model_price_field(name)?;
    let amount = per_token.map_or_else(|| "$X".to_string(), |price| format_dollars(price * TOKENS_PER_PRICE));
    Some(format!(
        "`{name}` is retired: a price is per million tokens, as providers publish it, so write `{replacement}` with {amount}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_per_token_price_converts_to_the_published_one() {
        assert_eq!(format_dollars(0.00000025 * TOKENS_PER_PRICE), "$0.25");
        assert_eq!(format_dollars(0.000015 * TOKENS_PER_PRICE), "$15");
        assert_eq!(format_dollars(0.0), "$0");
    }

    #[test]
    fn each_retired_name_names_its_replacement() {
        let hint = retired_model_price_hint("cost_per_token_in", Some(0.00000015)).unwrap();
        assert!(hint.contains("input_cost_per_million") && hint.contains("$0.15"), "{hint}");
        let hint = retired_model_price_hint("cost_per_token_out", None).unwrap();
        assert!(hint.contains("output_cost_per_million"), "{hint}");
        assert_eq!(retired_model_price_hint("capability", None), None);
    }
}
