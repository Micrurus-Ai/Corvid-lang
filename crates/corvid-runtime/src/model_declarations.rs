//! The `model` declarations a program makes, as each tier starts them (model
//! prices MP-1).
//!
//! The interpreter reads them from the IR; a native program carries them as
//! JSON its `main`, or a library's first call, installs before the runtime is
//! built. Both turn the same [`ModelDeclaration`] into the same registrations
//! through [`crate::Runtime::register_model_declaration`], so a declared model
//! reaches its provider, embeds, and is priced the same way on every tier.

use serde::{Deserialize, Serialize};

/// What a program declares about one model that the runtime acts on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelDeclaration {
    pub name: String,
    /// The provider that serves it and the provider's id for it.
    pub provider: Option<String>,
    pub model_id: Option<String>,
    /// `embeds: N`: it is an embedding model, its vectors this long.
    pub embeds: Option<u32>,
    /// `transcribes: true`: it turns audio into a transcript (AI breadth B1).
    #[serde(default)]
    pub transcribes: bool,
    /// `speaks:` and `voice:`: it turns text into speech in that format and
    /// voice (AI breadth B2).
    #[serde(default)]
    pub speaks: Option<String>,
    #[serde(default)]
    pub voice: Option<String>,
    /// `draws:` and `size:`: it draws images in that format and size (AI
    /// breadth B3).
    #[serde(default)]
    pub draws: Option<String>,
    #[serde(default)]
    pub size: Option<String>,
    #[serde(default)]
    pub quality: Option<String>,
    /// What a million tokens cost on it, in dollars.
    pub price: Option<DeclaredPrice>,
    /// What it declares for capability routing (declared model routing
    /// DM-1).
    #[serde(default)]
    pub routing: DeclaredRouting,
    /// The longest prompt it takes, in tokens, when declared.
    #[serde(default)]
    pub context_window: Option<u64>,
}

/// A declared model's routing fields.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeclaredRouting {
    pub capability: Option<String>,
    pub output_format: Option<String>,
    pub privacy_tier: Option<String>,
    pub jurisdiction: Option<String>,
    pub latency_tier: Option<String>,
}

/// A declared price per million tokens, exact as the source writes it
/// (exact money XM-1). Written as JSON numbers where they read back
/// exactly, and as decimal text otherwise (`corvid_decimal::json_number`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DeclaredPrice {
    #[serde(with = "corvid_decimal::json_number")]
    pub input_per_million: corvid_decimal::Decimal,
    #[serde(with = "corvid_decimal::json_number")]
    pub output_per_million: corvid_decimal::Decimal,
    /// A million prompt tokens read from the provider's cache (AI breadth
    /// B6c); `None` prices a read at the input price.
    #[serde(default, with = "corvid_decimal::json_number::option")]
    pub cache_read_per_million: Option<corvid_decimal::Decimal>,
    /// A million prompt tokens written to the provider's cache.
    #[serde(default, with = "corvid_decimal::json_number::option")]
    pub cache_write_per_million: Option<corvid_decimal::Decimal>,
    /// A million prompt and completion tokens through the provider's batch
    /// API (batch requests BR-3).
    #[serde(default, with = "corvid_decimal::json_number::option_pair")]
    pub batch_per_million: Option<(corvid_decimal::Decimal, corvid_decimal::Decimal)>,
}

impl DeclaredPrice {
    /// The input price per token, as a number: what capability routing
    /// ranks candidates by. Charges use [`Self::prices`], exactly.
    pub fn per_token_in(&self) -> f64 {
        self.input_per_million.to_float() / corvid_ast::TOKENS_PER_PRICE
    }

    /// The output price per token, as a number, for ranking.
    pub fn per_token_out(&self) -> f64 {
        self.output_per_million.to_float() / corvid_ast::TOKENS_PER_PRICE
    }

    /// The declared prices, for [`crate::CallPrices::cost`]: exactly the
    /// amounts written.
    pub fn prices(&self) -> Option<crate::CallPrices> {
        Some(crate::CallPrices {
            input_per_million: self.input_per_million,
            output_per_million: self.output_per_million,
            cache_read_per_million: self.cache_read_per_million,
            cache_write_per_million: self.cache_write_per_million,
            batch_per_million: self.batch_per_million,
        })
    }
}

impl ModelDeclaration {
    pub fn from_ir(model: &corvid_ir::IrModel) -> Self {
        ModelDeclaration {
            name: model.name.clone(),
            provider: model.provider.clone(),
            model_id: model.provider_model.clone(),
            embeds: model.embeds,
            transcribes: model.transcribes,
            speaks: model.speaks.clone(),
            voice: model.voice.clone(),
            draws: model.draws.clone(),
            size: model.size.clone(),
            quality: model.quality.clone(),
            routing: DeclaredRouting {
                capability: model.routing.capability.clone(),
                output_format: model.routing.output_format.clone(),
                privacy_tier: model.routing.privacy_tier.clone(),
                jurisdiction: model.routing.jurisdiction.clone(),
                latency_tier: model.routing.latency_tier.clone(),
            },
            context_window: model.context_window,
            price: model.price.map(|price| DeclaredPrice {
                input_per_million: price.input_per_million,
                output_per_million: price.output_per_million,
                cache_read_per_million: price.cache_read_per_million,
                cache_write_per_million: price.cache_write_per_million,
                batch_per_million: price.batch_per_million,
            }),
        }
    }

    /// Whether the runtime has anything to register for it.
    fn acts_on(&self) -> bool {
        (self.provider.is_some() && self.model_id.is_some()) || self.price.is_some()
    }
}

/// The program's model declarations the runtime acts on.
pub fn model_declarations(ir: &corvid_ir::IrFile) -> Vec<ModelDeclaration> {
    ir.models.iter().map(ModelDeclaration::from_ir).filter(ModelDeclaration::acts_on).collect()
}

/// The declarations a native program embeds, or `None` when it has none.
pub fn model_declarations_json(ir: &corvid_ir::IrFile) -> Option<String> {
    let declarations = model_declarations(ir);
    if declarations.is_empty() {
        return None;
    }
    Some(serde_json::to_string(&declarations).expect("model declarations serialize"))
}

pub fn model_declarations_from_json(text: &str) -> Result<Vec<ModelDeclaration>, String> {
    serde_json::from_str(text).map_err(|error| format!("the embedded model declarations are not readable: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declaration_survives_the_trip_a_native_program_makes() {
        let declarations = vec![ModelDeclaration {
            name: "fast".into(),
            provider: Some("openai".into()),
            model_id: Some("gpt-4o-mini".into()),
            embeds: None,
            transcribes: false,
            speaks: None,
            voice: None,
            draws: None,
            size: None,
            quality: None,
            routing: Default::default(),
            context_window: None,
            price: Some(DeclaredPrice {
                input_per_million: amount("0.15"),
                output_per_million: amount("0.6"),
                cache_read_per_million: Some(amount("0.075")),
                cache_write_per_million: None,
                batch_per_million: None,
            }),
        }];
        let text = serde_json::to_string(&declarations).unwrap();
        assert_eq!(model_declarations_from_json(&text).unwrap(), declarations);
    }

    #[test]
    fn a_price_per_million_is_a_price_per_token() {
        let price = DeclaredPrice { input_per_million: amount("3"), output_per_million: amount("15"), cache_read_per_million: None, cache_write_per_million: None, batch_per_million: None };
        assert!((price.per_token_in() - 0.000003).abs() < 1e-15);
        assert!((price.per_token_out() - 0.000015).abs() < 1e-15);
    }

    fn amount(text: &str) -> corvid_decimal::Decimal {
        corvid_decimal::Decimal::parse(text).unwrap()
    }

    /// A declared price travels to a native binary as JSON and back
    /// exactly, an amount no number holds as decimal text (XM-1).
    #[test]
    fn a_declared_price_travels_exactly() {
        let price = DeclaredPrice {
            input_per_million: amount("0.15"),
            output_per_million: amount("0.1234567890123456789012345678"),
            cache_read_per_million: None,
            cache_write_per_million: None,
            batch_per_million: Some((amount("0.075"), amount("0.3"))),
        };
        let text = serde_json::to_string(&price).unwrap();
        assert!(text.contains(r#""input_per_million":0.15"#) && text.contains(r#""0.1234567890123456789012345678""#), "{text}");
        assert_eq!(serde_json::from_str::<DeclaredPrice>(&text).unwrap(), price);
    }
}
