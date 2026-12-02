//! The contract's cost estimate (model prices MP-4b): each action's upper
//! bound on its model cost, the models with their prices, and the table the
//! bound is priced with.
//!
//! The compiler sets the token and call bounds (`corvid_types::effects::
//! cost_bound`); this prices them. A build prices with the declared prices;
//! `corvid serve` prices with the deployment's effective ones and its
//! default model, so the page, an authorized assistant and the runtime price
//! a call the same way. Amounts are exact decimal strings, as frontend
//! review item 18 asked: a page that rounds rounds up.

use corvid_ast::{Decl, DimensionValue, File, ModelDecl};
use corvid_types::effects::amount::Decimal;
use corvid_types::effects::{CostBound, CostEstimate, ModelPrice, Pricing};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// An action's model-cost bound, as the contract publishes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractCost {
    /// The most the action's model calls can cost, in dollars, as an exact
    /// decimal (`"0"` for a known zero); `null` when it is not known.
    pub bound_usd: Option<String>,
    /// Why the bound is not known: never empty when `bound_usd` is `null`,
    /// in a fixed order, with repeated causes removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unknown_because: Vec<ContractCostReason>,
}

/// One reason a bound is not known. A client shows `message` for a `kind`
/// it does not know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractCostReason {
    pub kind: String,
    /// The declaration: its name, qualified by its module's path when it is
    /// imported.
    pub subject: String,
    pub message: String,
}

impl ContractCost {
    pub fn of(bound: CostBound) -> Self {
        match bound {
            CostBound::Known(amount) => Self { bound_usd: Some(amount.to_string()), unknown_because: Vec::new() },
            CostBound::Unknown(reasons) => Self {
                bound_usd: None,
                unknown_because: reasons
                    .into_iter()
                    .map(|reason| ContractCostReason {
                        kind: reason.kind.as_str().to_string(),
                        subject: reason.subject,
                        message: reason.message,
                    })
                    .collect(),
            },
        }
    }
}

/// Where a model's price comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PricedBy {
    /// The `model` declaration in the source.
    Declared,
    /// The deployment's `corvid.toml`, over the declaration.
    Configured,
    Unpriced,
}

/// A model and its prices per million tokens, as exact decimal strings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractModel {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    pub input_per_million: Option<String>,
    pub output_per_million: Option<String>,
    pub cache_read_per_million: Option<String>,
    pub cache_write_per_million: Option<String>,
    pub priced_by: PricedBy,
}

/// A model's prices per million tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelPrices {
    pub input_per_million: Decimal,
    pub output_per_million: Decimal,
    pub cache_read_per_million: Option<Decimal>,
    pub cache_write_per_million: Option<Decimal>,
    /// The input and output prices through the provider's batch API (batch
    /// requests BR-3), declared together or not at all.
    pub batch_per_million: Option<(Decimal, Decimal)>,
}

#[derive(Debug, Clone)]
struct PricedModel {
    provider: Option<String>,
    prices: Option<ModelPrices>,
    priced_by: PricedBy,
    declared: bool,
}

/// The prices a contract's bounds are computed with.
#[derive(Debug, Clone, Default)]
pub struct ContractPricing {
    models: BTreeMap<String, PricedModel>,
    default_model: Option<String>,
    reply_schema_tokens: HashMap<String, u64>,
    /// Whether the reply schemas were measured: until they are, a
    /// structured reply's bound is unknown, never counted as nothing.
    schemas_measured: bool,
}

impl ContractPricing {
    /// The source's own prices: each `model` declaration's.
    pub fn declared(file: &File) -> Self {
        let mut pricing = Self::default();
        for decl in &file.decls {
            if let Decl::Model(model) = decl {
                let prices = declared_prices(model);
                pricing.models.insert(
                    model.name.name.clone(),
                    PricedModel {
                        provider: name_field(model, "provider"),
                        priced_by: if prices.is_some() { PricedBy::Declared } else { PricedBy::Unpriced },
                        prices,
                        declared: true,
                    },
                );
            }
        }
        pricing
    }

    /// The deployment prices `model` at `prices`, from its configuration,
    /// over any declared price. A model the source does not declare, such as
    /// the default model, is added.
    pub fn configure(&mut self, model: &str, provider: Option<String>, prices: ModelPrices, priced_by: PricedBy) {
        let entry = self.models.entry(model.to_string()).or_insert(PricedModel {
            provider: None,
            prices: None,
            priced_by: PricedBy::Unpriced,
            declared: false,
        });
        if entry.provider.is_none() {
            entry.provider = provider;
        }
        entry.prices = Some(prices);
        entry.priced_by = priced_by;
    }

    /// The model a prompt that names none runs on.
    pub fn set_default_model(&mut self, model: &str, provider: Option<String>) {
        self.default_model = Some(model.to_string());
        self.models.entry(model.to_string()).or_insert(PricedModel {
            provider,
            prices: None,
            priced_by: PricedBy::Unpriced,
            declared: false,
        });
    }

    /// The tokens of each prompt's reply schema, by prompt name: the schema
    /// the runtime sends, as `corvid_prompt_format::reply_schema` builds it,
    /// at one token per byte at most.
    pub fn count_reply_schemas(&mut self, ir: &corvid_ir::IrFile) {
        self.schemas_measured = true;
        let types: HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
        for prompt in &ir.prompts {
            let reply = match &prompt.return_ty {
                corvid_types::Type::Stream(inner) => inner.as_ref(),
                other => other,
            };
            if let Some(schema) = corvid_prompt_format::reply_schema(reply, &types) {
                self.reply_schema_tokens.insert(prompt.name.clone(), schema.to_string().len() as u64);
            }
        }
    }

    /// The models the contract lists: every declared one, and any other a
    /// prompt runs on, such as the deployment's default.
    pub fn models(&self) -> Vec<ContractModel> {
        self.models
            .iter()
            .filter(|(name, model)| model.declared || self.default_model.as_deref() == Some(name.as_str()))
            .map(|(name, model)| {
                let text = |amount: Option<Decimal>| amount.map(|amount| amount.to_string());
                ContractModel {
                    name: name.clone(),
                    provider: model.provider.clone(),
                    input_per_million: text(model.prices.map(|p| p.input_per_million)),
                    output_per_million: text(model.prices.map(|p| p.output_per_million)),
                    cache_read_per_million: text(model.prices.and_then(|p| p.cache_read_per_million)),
                    cache_write_per_million: text(model.prices.and_then(|p| p.cache_write_per_million)),
                    priced_by: model.priced_by,
                }
            })
            .collect()
    }

    /// The bound of `estimate` under these prices.
    pub fn bound(&self, estimate: &CostEstimate) -> ContractCost {
        ContractCost::of(corvid_types::effects::cost_bound(estimate, self))
    }
}

impl Pricing for ContractPricing {
    fn price(&self, model: &str) -> ModelPrice {
        let Some(priced) = self.models.get(model) else {
            return ModelPrice::Unpriced;
        };
        match priced.prices {
            // An input token may be a cache read or a cache write, which can
            // cost more than a plain one, so a bound takes the dearest.
            Some(prices) => ModelPrice::Priced {
                input_per_million: [prices.cache_read_per_million, prices.cache_write_per_million]
                    .into_iter()
                    .flatten()
                    .fold(prices.input_per_million, Decimal::max),
                output_per_million: prices.output_per_million,
            },
            None if priced
                .provider
                .as_deref()
                .is_some_and(|provider| corvid_types::UNBILLED_MODEL_PROVIDERS.contains(&provider)) =>
            {
                ModelPrice::Free
            }
            None => ModelPrice::Unpriced,
        }
    }

    fn batch_price(&self, model: &str) -> ModelPrice {
        match (self.price(model), self.models.get(model).and_then(|priced| priced.prices).and_then(|prices| prices.batch_per_million)) {
            // A batch input token may still be a cache read or write, so the
            // bound takes the dearest of those and the batch input price.
            (ModelPrice::Priced { .. }, Some((input, output))) => {
                let prices = self.models[model].prices.expect("priced");
                ModelPrice::Priced {
                    input_per_million: [prices.cache_read_per_million, prices.cache_write_per_million].into_iter().flatten().fold(input, Decimal::max),
                    output_per_million: output,
                }
            }
            (price, _) => price,
        }
    }

    fn default_model(&self) -> Option<String> {
        self.default_model.clone()
    }

    fn reply_schema_tokens(&self, prompt: &str) -> Option<u64> {
        // A measured program's prompt with no entry asks for a text reply.
        self.schemas_measured.then(|| self.reply_schema_tokens.get(prompt).copied().unwrap_or(0))
    }
}

fn declared_prices(model: &ModelDecl) -> Option<ModelPrices> {
    let cost = |field: &str| {
        model.fields.iter().find_map(|f| match &f.value {
            DimensionValue::Cost(amount) if f.name.name == field => Some(*amount),
            _ => None,
        })
    };
    Some(ModelPrices {
        input_per_million: cost(corvid_ast::MODEL_INPUT_PRICE_FIELD)?,
        output_per_million: cost(corvid_ast::MODEL_OUTPUT_PRICE_FIELD)?,
        cache_read_per_million: cost(corvid_ast::MODEL_CACHE_READ_PRICE_FIELD),
        cache_write_per_million: cost(corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD),
        batch_per_million: cost(corvid_ast::MODEL_BATCH_INPUT_PRICE_FIELD).zip(cost(corvid_ast::MODEL_BATCH_OUTPUT_PRICE_FIELD)),
    })
}

fn name_field(model: &ModelDecl, field: &str) -> Option<String> {
    model.fields.iter().find_map(|f| match &f.value {
        DimensionValue::Name(value) if f.name.name == field => Some(value.clone()),
        _ => None,
    })
}

impl ContractPricing {
    /// The models it prices, by name: every declared one and any configured.
    pub fn model_names(&self) -> Vec<String> {
        self.models.keys().cloned().collect()
    }
}
