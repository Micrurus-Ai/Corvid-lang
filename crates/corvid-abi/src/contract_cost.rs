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
use corvid_types::effects::{CostBound, CostEstimate, CostPlan, ModelPrice, Pricing};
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
    /// The models a failed call to this one moves to, in order, from the
    /// `corvid.toml` the contract was priced with (`fall_back_to`). The
    /// bound of a call to this model covers them. Absent when it moves to
    /// none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fall_back_to: Vec<String>,
}

/// A model's prices per million tokens. Its JSON holds each price as exact
/// decimal text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelPrices {
    #[serde(with = "corvid_decimal::json_text")]
    pub input_per_million: Decimal,
    #[serde(with = "corvid_decimal::json_text")]
    pub output_per_million: Decimal,
    #[serde(with = "price_text::optional")]
    pub cache_read_per_million: Option<Decimal>,
    #[serde(with = "price_text::optional")]
    pub cache_write_per_million: Option<Decimal>,
    /// The input and output prices through the provider's batch API (batch
    /// requests BR-3), declared together or not at all.
    #[serde(with = "price_text::optional_pair")]
    pub batch_per_million: Option<(Decimal, Decimal)>,
}

/// Serde for prices that may be absent, as exact decimal text.
mod price_text {
    use super::Decimal;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Text(#[serde(with = "corvid_decimal::json_text")] Decimal);

    pub mod optional {
        use super::*;
        pub fn serialize<S: Serializer>(value: &Option<Decimal>, serializer: S) -> Result<S::Ok, S::Error> {
            value.map(Text).serialize(serializer)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Decimal>, D::Error> {
            Ok(Option::<Text>::deserialize(deserializer)?.map(|text| text.0))
        }
    }

    pub mod optional_pair {
        use super::*;
        pub fn serialize<S: Serializer>(value: &Option<(Decimal, Decimal)>, serializer: S) -> Result<S::Ok, S::Error> {
            value.map(|(input, output)| (Text(input), Text(output))).serialize(serializer)
        }
        pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<(Decimal, Decimal)>, D::Error> {
            Ok(Option::<(Text, Text)>::deserialize(deserializer)?.map(|(input, output)| (input.0, output.0)))
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PricedModel {
    provider: Option<String>,
    prices: Option<ModelPrices>,
    priced_by: PricedBy,
    declared: bool,
    /// The most tokens the model counts for one image, when its provider
    /// publishes it: from the declaration by the runtime's own rule
    /// (`corvid_ast::declared_image_token_ceiling`), or from the runtime
    /// that prices the contract.
    #[serde(default)]
    image_tokens: Option<u64>,
    /// The models a failed call to it moves to, in order.
    #[serde(default)]
    fall_back_to: Vec<String>,
}

impl PricedModel {
    /// A model the source does not declare, before anything prices it.
    fn undeclared(provider: Option<String>) -> Self {
        Self { provider, prices: None, priced_by: PricedBy::Unpriced, declared: false, image_tokens: None, fall_back_to: Vec::new() }
    }
}

/// The prices a contract's bounds are computed with. Its JSON is what a
/// built program reads to price its contract when it starts
/// ([`ContractPlan`]).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContractPricing {
    models: BTreeMap<String, PricedModel>,
    default_model: Option<String>,
    reply_schema_tokens: HashMap<String, u64>,
    /// Whether the reply schemas were measured: until they are, a
    /// structured reply's bound is unknown, never counted as nothing.
    schemas_measured: bool,
    /// Why the `corvid.toml` that prices the calls could not be read, when
    /// it could not: every bound is then unknown.
    #[serde(default)]
    unreadable: Option<String>,
}

impl ContractPricing {
    /// The source's own prices: each `model` declaration's, in `file` and
    /// in every module it imports, found as a model's `max_tokens` is
    /// ([`program_models`](corvid_types::effects::program_models)).
    pub fn declared(file: &File, imports: Option<&corvid_types::CostImports<'_>>) -> Self {
        let mut pricing = Self::default();
        for model in corvid_types::effects::program_models(file, imports) {
            let prices = declared_prices(model);
            let provider = name_field(model, "provider");
            let image_tokens = corvid_ast::declared_image_token_ceiling(&model.name.name, provider.as_deref(), name_field(model, "name").as_deref());
            pricing.models.insert(
                model.name.name.clone(),
                PricedModel {
                    provider,
                    priced_by: if prices.is_some() { PricedBy::Declared } else { PricedBy::Unpriced },
                    prices,
                    declared: true,
                    image_tokens,
                    fall_back_to: Vec::new(),
                },
            );
        }
        pricing
    }

    /// The deployment prices `model` at `prices`, from its configuration,
    /// over any declared price. A model the source does not declare, such as
    /// the default model, is added.
    pub fn configure(&mut self, model: &str, provider: Option<String>, prices: ModelPrices, priced_by: PricedBy) {
        let entry = self.models.entry(model.to_string()).or_insert_with(|| PricedModel::undeclared(None));
        if entry.provider.is_none() {
            entry.provider = provider;
        }
        entry.prices = Some(prices);
        entry.priced_by = priced_by;
    }

    /// The model a prompt that names none runs on.
    pub fn set_default_model(&mut self, model: &str, provider: Option<String>) {
        self.default_model = Some(model.to_string());
        self.models.entry(model.to_string()).or_insert_with(|| PricedModel::undeclared(provider));
    }

    /// A failed call to `model` moves to `fallbacks`, in order, each with
    /// the provider that serves it (`fall_back_to` in the `corvid.toml` that
    /// prices the calls). One the source does not declare is added.
    pub fn set_fallbacks(&mut self, model: &str, fallbacks: Vec<(String, Option<String>)>) {
        for (fallback, provider) in &fallbacks {
            self.models.entry(fallback.clone()).or_insert_with(|| PricedModel::undeclared(provider.clone()));
        }
        if let Some(entry) = self.models.get_mut(model) {
            entry.fall_back_to = fallbacks.into_iter().map(|(fallback, _)| fallback).collect();
        }
    }

    /// The `corvid.toml` that prices the calls could not be read, for `why`,
    /// so no bound is known.
    pub fn set_unreadable(&mut self, why: String) {
        self.unreadable = Some(why);
    }

    /// Whether anything outside the source changes what a call here can
    /// cost: a configured price, or a model a failed call moves to.
    pub fn is_configured(&self) -> bool {
        self.models.values().any(|model| model.priced_by == PricedBy::Configured || !model.fall_back_to.is_empty())
    }

    /// The runtime that prices the contract counts one image on `model` at
    /// `image_tokens`, its own ceiling for that model, over the
    /// declaration's: a deployment's model catalog can name it differently.
    pub fn set_image_tokens(&mut self, model: &str, image_tokens: Option<u64>) {
        if let Some(entry) = self.models.get_mut(model) {
            entry.image_tokens = image_tokens;
        }
    }

    /// The tokens of each prompt's reply schema, by prompt name: the schema
    /// the runtime sends, as `corvid_prompt_format::reply_schema` builds it,
    /// at one token per byte at most.
    pub fn count_reply_schemas(&mut self, ir: &corvid_ir::IrFile) {
        self.schemas_measured = true;
        let types: HashMap<_, _> = ir.types.iter().map(|ty| (ty.id, ty)).collect();
        for prompt in &ir.prompts {
            if let Some(schema) = corvid_prompt_format::prompt_reply_schema(&prompt.return_ty, &types) {
                // Two modules may each have a prompt of one name: the
                // larger of their schemas holds for either.
                let tokens = schema.to_string().len() as u64;
                self.reply_schema_tokens.entry(prompt.name.clone()).and_modify(|known| *known = tokens.max(*known)).or_insert(tokens);
            }
        }
    }

    /// The models the contract lists: every declared one, any other a
    /// prompt runs on, such as the deployment's default, and those a failed
    /// call to one of them moves to.
    pub fn models(&self) -> Vec<ContractModel> {
        let runs = |name: &str, model: &PricedModel| model.declared || self.default_model.as_deref() == Some(name);
        let moved_to: std::collections::BTreeSet<&str> =
            self.models.iter().filter(|(name, model)| runs(name, model)).flat_map(|(_, model)| model.fall_back_to.iter().map(String::as_str)).collect();
        self.models
            .iter()
            .filter(|(name, model)| runs(name, model) || moved_to.contains(name.as_str()))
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
                    fall_back_to: model.fall_back_to.clone(),
                }
            })
            .collect()
    }

    /// The bound of `estimate` under these prices.
    pub fn bound(&self, estimate: &CostEstimate) -> ContractCost {
        ContractCost::of(corvid_types::effects::cost_bound(estimate, self))
    }

    /// The bound of `plan` under these prices.
    pub fn bound_plan(&self, plan: &CostPlan) -> ContractCost {
        ContractCost::of(corvid_types::effects::plan_bound(plan, self))
    }
}

/// What prices a contract: the prices its source declares, and each
/// callable's cost plan by name. A built server carries it, and its program
/// prices the contract with its runtime's prices when it starts, as
/// `corvid serve` does.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContractPlan {
    pub pricing: ContractPricing,
    pub costs: BTreeMap<String, CostPlan>,
}

/// Prices `contract` with `pricing`: each callable's `cost` from its plan in
/// `costs`, and the `models` it lists. The one place a contract's costs are
/// set, whether emitted by the compiler or priced by a server when it
/// starts.
pub fn reprice(contract: &mut crate::app_contract::ApplicationContract, costs: &BTreeMap<String, CostPlan>, pricing: &ContractPricing) {
    let callables = contract
        .agents
        .iter_mut()
        .chain(contract.actions.iter_mut().map(|action| &mut action.callable))
        .chain(contract.prompts.iter_mut());
    for callable in callables {
        callable.capabilities.cost = costs.get(&callable.name).map(|plan| pricing.bound_plan(plan));
    }
    contract.models = pricing.models();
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

    fn fallbacks(&self, model: &str) -> Vec<String> {
        self.models.get(model).map(|priced| priced.fall_back_to.clone()).unwrap_or_default()
    }

    fn unreadable(&self) -> Option<String> {
        self.unreadable.clone()
    }

    fn image_tokens(&self, model: &str) -> Option<u64> {
        self.models.get(model).and_then(|priced| priced.image_tokens)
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
