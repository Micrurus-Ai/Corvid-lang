use corvid_ast::capability_satisfies;
use crate::errors::RuntimeError;
use corvid_decimal::{Decimal, DecimalError};

/// A million, the tokens a price is quoted for, as an exact amount.
const TOKENS_PER_PRICE_EXACT: i64 = 1_000_000;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct RegisteredModel {
    pub name: String,
    pub provider: Option<String>,
    pub capability: Option<String>,
    pub version: Option<String>,
    pub output_format: Option<String>,
    pub privacy_tier: Option<String>,
    pub jurisdiction: Option<String>,
    pub latency_tier: Option<String>,
    pub context_window: Option<u64>,
    pub structured_output: bool,
    pub tool_calling: bool,
    pub embeddings: bool,
    pub multimodal: Vec<String>,
    pub task_capabilities: Vec<String>,
    pub cost_per_token_in: f64,
    pub cost_per_token_out: f64,
    /// Whether the entry gives a price, so a table that leaves the price out
    /// is told apart from a free model (model prices MP-1).
    pub priced: bool,
    /// What a prompt token read from the provider's cache costs (AI
    /// breadth B6c), or `None` to price it at `cost_per_token_in`.
    pub cost_per_cache_read_token: Option<f64>,
    /// What a prompt token written to the provider's cache costs, or
    /// `None` when not declared.
    pub cost_per_cache_write_token: Option<f64>,
    /// What a prompt and a completion token cost through the provider's
    /// batch API (batch requests BR-3), or `None` for the ordinary prices.
    pub cost_per_batch_token: Option<(f64, f64)>,
    /// The models a failed call to this one may move to, in order
    /// (`fall_back_to = ["backup"]`). Empty: a failed call fails. Where a
    /// person's prompt goes and what it costs is the author's choice, so
    /// failover is declared, never inferred.
    pub fall_back_to: Vec<String>,
    /// The most tokens it counts for one image a prompt sends, from its
    /// provider's published rule (`corvid_ast::image_token_ceiling`), or
    /// `None` when none is published.
    pub image_token_ceiling: Option<u64>,
}

/// The size of a prompt as an estimate sees it before the call: its text's
/// tokens and how many images it sends. Each candidate model counts the
/// images at its own ceiling, so a route compares what each model would
/// charge for the whole request. A bare token count is a prompt with no
/// image.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PromptSize {
    pub text_tokens: u64,
    pub images: u64,
}

impl PromptSize {
    pub fn new(text_tokens: u64, images: u64) -> Self {
        Self { text_tokens, images }
    }
}

impl From<u64> for PromptSize {
    fn from(text_tokens: u64) -> Self {
        Self { text_tokens, images: 0 }
    }
}

/// A model's prices per million tokens, as exact amounts, from its
/// declaration or its catalog entry, and the one formula that prices a call
/// with them (AI breadth B6c; exact money EM-1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CallPrices {
    pub input_per_million: Decimal,
    pub output_per_million: Decimal,
    /// `None` prices a cache read at the input price.
    pub cache_read_per_million: Option<Decimal>,
    pub cache_write_per_million: Option<Decimal>,
    /// The input and output prices through the provider's batch API (batch
    /// requests BR-3); `None` prices a batch call at the ordinary prices,
    /// which can only over-count.
    pub batch_per_million: Option<(Decimal, Decimal)>,
}

#[cfg(test)]
mod per_million_tests {
    use super::*;

    /// The record carries the rates as a declaration writes them, so a
    /// replay or an audit recomputes the cost from the event alone.
    #[test]
    fn a_calls_rates_read_back_per_million() {
        let prices = CallPrices::per_token(0.00000015, 0.0000006, None, Some(0.0000001875)).unwrap();
        let json = prices.per_million_json();
        let rate = |field: &str| json[field].as_f64().unwrap();
        assert!((rate(corvid_ast::MODEL_INPUT_PRICE_FIELD) - 0.15).abs() < 1e-9);
        assert!((rate(corvid_ast::MODEL_OUTPUT_PRICE_FIELD) - 0.6).abs() < 1e-9);
        assert!(json[corvid_ast::MODEL_CACHE_READ_PRICE_FIELD].is_null());
        assert!((rate(corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD) - 0.1875).abs() < 1e-9);
    }

    fn exact(text: &str) -> Decimal {
        Decimal::parse(text).unwrap()
    }

    /// A call's cost is exact: the written prices, times the tokens, over a
    /// million, with nothing rounded (exact money EM-1).
    #[test]
    fn a_calls_cost_is_exact() {
        let prices = CallPrices::per_million(0.15, 0.60, None, None).unwrap();
        let usage = crate::llm::TokenUsage { prompt_tokens: 1000, completion_tokens: 500, ..Default::default() };
        assert_eq!(prices.cost(usage).unwrap(), exact("0.00045"));
        // Ten thousand such calls add up to exactly $4.50: no drift.
        let mut total = Decimal::ZERO;
        for _ in 0..10_000 {
            total = total.checked_add(&prices.cost(usage).unwrap()).unwrap();
        }
        assert_eq!(total, exact("4.5"));
    }

    /// A per-token price, as a catalog entry keeps it, reads back as the
    /// written per-million amount.
    #[test]
    fn a_per_token_price_reads_back_as_the_written_amount() {
        let prices = CallPrices::per_token(0.00000015, 0.0000006, Some(0.000000075), None).unwrap();
        assert_eq!(prices.input_per_million, exact("0.15"));
        assert_eq!(prices.output_per_million, exact("0.6"));
        assert_eq!(prices.cache_read_per_million, Some(exact("0.075")));
        assert!(CallPrices::per_million(f64::NAN, 0.0, None, None).is_none(), "an amount that is not a number prices nothing");
    }
}

impl CallPrices {
    /// Prices written per million tokens. Each amount is read as the
    /// shortest decimal that reads back as it, so `$0.15` is exactly 0.15.
    /// `None` when an amount is not a finite number.
    pub fn per_million(input: f64, output: f64, cache_read: Option<f64>, cache_write: Option<f64>) -> Option<Self> {
        Self::scaled(input, output, cache_read, cache_write, &Decimal::from_int(1))
    }

    /// Prices held per token, as a catalog entry keeps them, scaled to a
    /// million tokens exactly.
    pub fn per_token(input: f64, output: f64, cache_read: Option<f64>, cache_write: Option<f64>) -> Option<Self> {
        Self::scaled(input, output, cache_read, cache_write, &Decimal::from_int(TOKENS_PER_PRICE_EXACT))
    }

    fn scaled(input: f64, output: f64, cache_read: Option<f64>, cache_write: Option<f64>, by: &Decimal) -> Option<Self> {
        let exact = |amount: f64| Decimal::from_float(amount).ok()?.checked_mul(by).ok();
        let optional = |amount: Option<f64>| match amount {
            Some(amount) => exact(amount).map(Some),
            None => Some(None),
        };
        Some(Self {
            input_per_million: exact(input)?,
            output_per_million: exact(output)?,
            cache_read_per_million: optional(cache_read)?,
            cache_write_per_million: optional(cache_write)?,
            batch_per_million: None,
        })
    }

    /// These prices with batch prices written per million tokens. `None`
    /// when one is not a finite number.
    pub fn with_batch_per_million(self, batch: Option<(f64, f64)>) -> Option<Self> {
        self.with_batch_scaled(batch, &Decimal::from_int(1))
    }

    /// These prices with batch prices held per token, as a catalog entry
    /// keeps them.
    pub fn with_batch_per_token(self, batch: Option<(f64, f64)>) -> Option<Self> {
        self.with_batch_scaled(batch, &Decimal::from_int(TOKENS_PER_PRICE_EXACT))
    }

    fn with_batch_scaled(mut self, batch: Option<(f64, f64)>, by: &Decimal) -> Option<Self> {
        let exact = |amount: f64| Decimal::from_float(amount).ok()?.checked_mul(by).ok();
        self.batch_per_million = match batch {
            Some((input, output)) => Some((exact(input)?, exact(output)?)),
            None => None,
        };
        Some(self)
    }

    /// The prices a call through the provider's batch API is charged:
    /// the batch prices in place of the input and output prices when they
    /// are declared, and the ordinary prices when not.
    pub fn for_batch(&self) -> Self {
        let mut prices = *self;
        if let Some((input, output)) = self.batch_per_million {
            prices.input_per_million = input;
            prices.output_per_million = output;
        }
        prices
    }

    /// The rates as a model declaration writes them, in dollars per million
    /// tokens, for the `llm.usage` record (model prices MP-3): a replay or
    /// an audit recomputes a call's cost from the event alone.
    pub fn per_million_json(&self) -> serde_json::Value {
        let number = |rate: &Decimal| rate.to_float();
        let mut rates = serde_json::Map::new();
        rates.insert(corvid_ast::MODEL_INPUT_PRICE_FIELD.into(), number(&self.input_per_million).into());
        rates.insert(corvid_ast::MODEL_OUTPUT_PRICE_FIELD.into(), number(&self.output_per_million).into());
        rates.insert(corvid_ast::MODEL_CACHE_READ_PRICE_FIELD.into(), self.cache_read_per_million.as_ref().map(number).into());
        rates.insert(corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD.into(), self.cache_write_per_million.as_ref().map(number).into());
        if let Some((input, output)) = &self.batch_per_million {
            rates.insert(corvid_ast::MODEL_BATCH_INPUT_PRICE_FIELD.into(), number(input).into());
            rates.insert(corvid_ast::MODEL_BATCH_OUTPUT_PRICE_FIELD.into(), number(output).into());
        }
        serde_json::Value::Object(rates)
    }

    /// What a call with `usage` costs: cache reads and writes at their own
    /// prices and the rest of the prompt at the input price. The cache
    /// counts are part of `prompt_tokens`, as every adapter reports them. A
    /// read with no declared price is priced at the input price, which can
    /// only over-count, because no provider charges more for a read. A
    /// write with no declared price is priced at the input price too, but a
    /// priced model is never asked to cache without one (the checker and
    /// `Runtime::require_cache_write_price` refuse it).
    ///
    /// Exact (exact money EM-1): each rate times its tokens, summed, then
    /// divided by a million once, with nothing rounded for any realistic
    /// price. An amount past what `Decimal` holds is an error, never a
    /// wrap or a silent $0.
    pub fn cost(&self, usage: crate::llm::TokenUsage) -> Result<Decimal, DecimalError> {
        let read = i64::from(usage.cache_read_tokens);
        let write = i64::from(usage.cache_write_tokens);
        let fresh = (i64::from(usage.prompt_tokens) - read - write).max(0);
        let term = |rate: &Decimal, tokens: i64| rate.checked_mul(&Decimal::from_int(tokens));
        let input = &self.input_per_million;
        let total = term(input, fresh)?
            .checked_add(&term(self.cache_read_per_million.as_ref().unwrap_or(input), read)?)?
            .checked_add(&term(self.cache_write_per_million.as_ref().unwrap_or(input), write)?)?
            .checked_add(&term(&self.output_per_million, i64::from(usage.completion_tokens))?)?;
        // Over a million is the point moved six places: exact, at the
        // amount's own scale, so totals keep their full range. Only a price
        // written past 22 decimal places needs more than `Decimal`'s 28, and
        // is rounded there, at a ten-octillionth of a dollar.
        match Decimal::from_parts(total.coefficient(), total.scale() + 6) {
            Err(DecimalError::TooManyFractionalDigits { .. }) => total.divide(
                &Decimal::from_int(TOKENS_PER_PRICE_EXACT),
                i64::from(corvid_decimal::MAX_SCALE),
                corvid_decimal::RoundingMode::HalfEven,
            ),
            exact => exact,
        }
    }
}

impl RegisteredModel {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            provider: None,
            capability: None,
            version: None,
            output_format: None,
            privacy_tier: None,
            jurisdiction: None,
            latency_tier: None,
            context_window: None,
            structured_output: false,
            tool_calling: false,
            embeddings: false,
            multimodal: Vec::new(),
            task_capabilities: Vec::new(),
            cost_per_token_in: 0.0,
            cost_per_token_out: 0.0,
            priced: false,
            cost_per_cache_read_token: None,
            cost_per_cache_write_token: None,
            cost_per_batch_token: None,
            fall_back_to: Vec::new(),
            image_token_ceiling: None,
        }
    }

    /// The models a failed call to this one may move to, in order.
    pub fn fall_back_to<I, S>(mut self, models: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.fall_back_to = models.into_iter().map(Into::into).collect();
        self
    }

    pub fn provider(mut self, provider: impl Into<String>) -> Self {
        self.provider = Some(provider.into());
        self
    }

    pub fn capability(mut self, capability: impl Into<String>) -> Self {
        self.capability = Some(capability.into());
        self
    }

    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.version = Some(version.into());
        self
    }

    pub fn output_format(mut self, output_format: impl Into<String>) -> Self {
        self.output_format = Some(output_format.into());
        self
    }

    pub fn privacy_tier(mut self, privacy_tier: impl Into<String>) -> Self {
        self.privacy_tier = Some(privacy_tier.into());
        self
    }

    pub fn jurisdiction(mut self, jurisdiction: impl Into<String>) -> Self {
        self.jurisdiction = Some(jurisdiction.into());
        self
    }

    pub fn latency_tier(mut self, latency_tier: impl Into<String>) -> Self {
        self.latency_tier = Some(latency_tier.into());
        self
    }

    pub fn context_window(mut self, context_window: u64) -> Self {
        self.context_window = Some(context_window);
        self
    }

    pub fn structured_output(mut self, supported: bool) -> Self {
        self.structured_output = supported;
        self
    }

    pub fn tool_calling(mut self, supported: bool) -> Self {
        self.tool_calling = supported;
        self
    }

    pub fn embeddings(mut self, supported: bool) -> Self {
        self.embeddings = supported;
        self
    }

    pub fn multimodal(mut self, tags: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.multimodal = tags.into_iter().map(Into::into).collect();
        self
    }

    pub fn task_capabilities(mut self, tags: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.task_capabilities = tags.into_iter().map(Into::into).collect();
        self
    }

    pub fn cost_per_token_in(mut self, cost: f64) -> Self {
        self.cost_per_token_in = cost;
        self.priced = true;
        self
    }

    pub fn cost_per_token_out(mut self, cost: f64) -> Self {
        self.cost_per_token_out = cost;
        self.priced = true;
        self
    }

    pub fn cost_per_cache_read_token(mut self, cost: f64) -> Self {
        self.cost_per_cache_read_token = Some(cost);
        self
    }

    pub fn cost_per_cache_write_token(mut self, cost: f64) -> Self {
        self.cost_per_cache_write_token = Some(cost);
        self
    }

    /// What a prompt and a completion token cost through the provider's
    /// batch API (batch requests BR-3).
    pub fn cost_per_batch_token(mut self, input: f64, output: f64) -> Self {
        self.cost_per_batch_token = Some((input, output));
        self
    }

    /// The prompt tokens a call of this size is estimated at on this model:
    /// its text, and each image at the model's ceiling. A model whose
    /// family publishes no ceiling counts an image at the largest of its
    /// provider's, and one whose provider publishes none at nothing, which
    /// the provider's own count corrects when the call is charged.
    pub fn estimated_prompt_tokens(&self, prompt: impl Into<PromptSize>) -> u64 {
        let prompt = prompt.into();
        prompt.text_tokens.saturating_add(prompt.images.saturating_mul(self.image_tokens_counted()))
    }

    /// What one image counts at on this model where a figure is needed: its
    /// ceiling, or the largest of its provider's when its family publishes
    /// none. Nothing when its provider publishes none.
    pub fn image_tokens_counted(&self) -> u64 {
        self.image_token_ceiling
            .or_else(|| self.provider.as_deref().and_then(corvid_ast::largest_image_token_ceiling))
            .unwrap_or(0)
    }

    /// The cost of a call of this size, for ranking candidates: an
    /// estimate, so a price that does not read as an amount ranks at $0.
    pub fn estimated_cost(&self, prompt: impl Into<PromptSize>, completion_tokens: u64) -> f64 {
        let prompt_tokens = self.estimated_prompt_tokens(prompt);
        let usage = crate::llm::TokenUsage {
            prompt_tokens: u32::try_from(prompt_tokens).unwrap_or(u32::MAX),
            completion_tokens: u32::try_from(completion_tokens).unwrap_or(u32::MAX),
            ..Default::default()
        };
        self.prices().and_then(|prices| prices.cost(usage).ok()).map_or(0.0, |cost| cost.to_float())
    }

    /// The entry's prices, for [`CallPrices::cost`].
    /// `None` when a price is not a finite number.
    pub fn prices(&self) -> Option<CallPrices> {
        CallPrices::per_token(self.cost_per_token_in, self.cost_per_token_out, self.cost_per_cache_read_token, self.cost_per_cache_write_token)?
            .with_batch_per_token(self.cost_per_batch_token)
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelCatalog {
    models: BTreeMap<String, RegisteredModel>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelSelection {
    pub model: String,
    pub provider: Option<String>,
    pub capability_required: Option<String>,
    pub capability_picked: Option<String>,
    pub version: Option<String>,
    pub output_format_required: Option<String>,
    pub output_format_picked: Option<String>,
    pub privacy_tier: Option<String>,
    pub jurisdiction: Option<String>,
    pub latency_tier: Option<String>,
    pub context_window: Option<u64>,
    pub structured_output: bool,
    pub tool_calling: bool,
    pub embeddings: bool,
    pub multimodal: Vec<String>,
    pub task_capabilities: Vec<String>,
    pub cost_estimate: f64,
}

impl ModelCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, model: RegisteredModel) {
        self.models.insert(model.name.clone(), model);
    }

    pub fn extend(&mut self, other: Self) {
        for model in other.models.into_values() {
            self.register(model);
        }
    }

    pub fn get(&self, name: &str) -> Option<&RegisteredModel> {
        self.models.get(name)
    }

    pub fn names(&self) -> Vec<String> {
        self.models.keys().cloned().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.models.is_empty()
    }

    pub fn load_from_path(path: &Path) -> Result<Option<Self>, RuntimeError> {
        let body = match std::fs::read_to_string(path) {
            Ok(body) => body,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => {
                return Err(RuntimeError::ModelCatalogParse {
                    path: path.to_path_buf(),
                    message: err.to_string(),
                })
            }
        };
        let value = toml::from_str::<toml::Value>(&body).map_err(|err| RuntimeError::ModelCatalogParse {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?;
        parse_catalog_toml(path, value).map(Some)
    }

    pub fn load_walking(start: &Path) -> Result<Option<Self>, RuntimeError> {
        let mut cur = Some(start);
        while let Some(dir) = cur {
            let candidate = dir.join("corvid.toml");
            if candidate.exists() {
                return Self::load_from_path(&candidate);
            }
            cur = dir.parent();
        }
        Ok(None)
    }

    pub fn select_cheapest_by_capability(
        &self,
        required_capability: &str,
        prompt_tokens: impl Into<PromptSize>,
        completion_tokens: u64,
    ) -> Result<ModelSelection, RuntimeError> {
        let prompt_tokens: PromptSize = prompt_tokens.into();
        self.select_cheapest_by_requirements(
            Some(required_capability),
            None,
            prompt_tokens,
            completion_tokens,
        )
    }

    pub fn select_cheapest_by_requirements(
        &self,
        required_capability: Option<&str>,
        required_output_format: Option<&str>,
        prompt_tokens: impl Into<PromptSize>,
        completion_tokens: u64,
    ) -> Result<ModelSelection, RuntimeError> {
        let prompt_tokens: PromptSize = prompt_tokens.into();
        let available_models = self.names();
        let selected = self
            .models
            .values()
            .filter(|model| {
                required_capability
                    .map(|required| capability_satisfies(model.capability.as_deref(), required))
                    .unwrap_or(true)
            })
            .filter(|model| {
                required_output_format
                    .map(|required| model.output_format.as_deref() == Some(required))
                    .unwrap_or(true)
            })
            .min_by(|left, right| {
                let left_cost = left.estimated_cost(prompt_tokens, completion_tokens);
                let right_cost = right.estimated_cost(prompt_tokens, completion_tokens);
                left_cost
                    .partial_cmp(&right_cost)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| left.name.cmp(&right.name))
            })
            .ok_or_else(|| RuntimeError::NoEligibleModel {
                required_capability: required_capability.unwrap_or("any").to_string(),
                required_output_format: required_output_format.map(ToString::to_string),
                available_models,
            })?;

        Ok(ModelSelection {
            model: selected.name.clone(),
            provider: selected.provider.clone(),
            capability_required: required_capability.map(ToString::to_string),
            capability_picked: selected.capability.clone(),
            version: selected.version.clone(),
            output_format_required: required_output_format.map(ToString::to_string),
            output_format_picked: selected.output_format.clone(),
            privacy_tier: selected.privacy_tier.clone(),
            jurisdiction: selected.jurisdiction.clone(),
            latency_tier: selected.latency_tier.clone(),
            context_window: selected.context_window,
            structured_output: selected.structured_output,
            tool_calling: selected.tool_calling,
            embeddings: selected.embeddings,
            multimodal: selected.multimodal.clone(),
            task_capabilities: selected.task_capabilities.clone(),
            cost_estimate: selected.estimated_cost(prompt_tokens, completion_tokens),
        })
    }

    pub fn describe_named_model(
        &self,
        model_name: &str,
        prompt_tokens: impl Into<PromptSize>,
        completion_tokens: u64,
    ) -> ModelSelection {
        let prompt_tokens: PromptSize = prompt_tokens.into();
        match self.get(model_name) {
            Some(model) => ModelSelection {
                model: model.name.clone(),
                provider: model.provider.clone(),
                capability_required: None,
                capability_picked: model.capability.clone(),
                version: model.version.clone(),
                output_format_required: None,
                output_format_picked: model.output_format.clone(),
                privacy_tier: model.privacy_tier.clone(),
                jurisdiction: model.jurisdiction.clone(),
                latency_tier: model.latency_tier.clone(),
                context_window: model.context_window,
                structured_output: model.structured_output,
                tool_calling: model.tool_calling,
                embeddings: model.embeddings,
                multimodal: model.multimodal.clone(),
                task_capabilities: model.task_capabilities.clone(),
                cost_estimate: model.estimated_cost(prompt_tokens, completion_tokens),
            },
            None => ModelSelection {
                model: model_name.to_string(),
                provider: None,
                capability_required: None,
                capability_picked: None,
                version: None,
                output_format_required: None,
                output_format_picked: None,
                privacy_tier: None,
                jurisdiction: None,
                latency_tier: None,
                context_window: None,
                structured_output: false,
                tool_calling: false,
                embeddings: false,
                multimodal: Vec::new(),
                task_capabilities: Vec::new(),
                cost_estimate: 0.0,
            },
        }
    }

    /// The models a failed call to `primary_model` moves to, in the order
    /// its entry declares them (`fall_back_to`). Each is tried once, a
    /// fallback's own fallbacks are not, and only the one that answers is
    /// charged. The call, its price check and the cost bound all ask this.
    pub fn fallbacks_of(&self, primary_model: &str) -> Vec<&RegisteredModel> {
        let Some(primary) = self.get(primary_model) else {
            return Vec::new();
        };
        // Only the models the primary declares, in its order, and each
        // still within what the primary declares it needs.
        primary
            .fall_back_to
            .iter()
            .filter_map(|name| self.get(name))
            .filter(|candidate| candidate.name != primary.name && model_is_compatible_fallback(primary, candidate).is_ok())
            .collect()
    }

    /// Prices `pricing` as this catalog says: which models a failed call
    /// moves to, and each model's configured price over its declared one.
    /// The compiler prices a project's bounds with its `corvid.toml` through
    /// this, and a server its contract with its own
    /// (`Runtime::price_contract`), so neither leaves out a model the other
    /// counts.
    pub fn price_contract(&self, pricing: &mut corvid_abi::contract_cost::ContractPricing) {
        for model in pricing.model_names() {
            let fallbacks: Vec<(String, Option<String>)> =
                self.fallbacks_of(&model).into_iter().map(|fallback| (fallback.name.clone(), fallback.provider.clone())).collect();
            if !fallbacks.is_empty() {
                pricing.set_fallbacks(&model, fallbacks);
            }
        }
        for model in pricing.model_names() {
            let Some(entry) = self.get(&model) else { continue };
            if let Some(prices) = entry.prices().filter(|_| entry.priced) {
                pricing.configure(&model, entry.provider.clone(), prices.into(), corvid_abi::contract_cost::PricedBy::Configured);
            }
            // A declaration names the model as its provider knows it, so its
            // own ceiling stands.
            if corvid_types::effects::Pricing::image_tokens(pricing, &model).is_none() {
                pricing.set_image_tokens(&model, entry.image_token_ceiling);
            }
        }
    }
}

impl From<CallPrices> for corvid_abi::contract_cost::ModelPrices {
    fn from(prices: CallPrices) -> Self {
        Self {
            input_per_million: prices.input_per_million,
            output_per_million: prices.output_per_million,
            cache_read_per_million: prices.cache_read_per_million,
            cache_write_per_million: prices.cache_write_per_million,
            batch_per_million: prices.batch_per_million,
        }
    }
}

fn parse_catalog_toml(path: &Path, value: toml::Value) -> Result<ModelCatalog, RuntimeError> {
    let Some(root) = value.as_table() else {
        return Ok(ModelCatalog::new());
    };
    let Some(llm) = root.get("llm").and_then(toml::Value::as_table) else {
        return Ok(ModelCatalog::new());
    };
    let Some(models) = llm.get("models").and_then(toml::Value::as_table) else {
        return Ok(ModelCatalog::new());
    };

    let mut catalog = ModelCatalog::new();
    for (name, spec) in models {
        let Some(spec) = spec.as_table() else {
            return Err(RuntimeError::ModelCatalogParse {
                path: path.to_path_buf(),
                message: format!("`[llm.models.{name}]` must be a table"),
            });
        };
        let capability = spec
            .get("capability")
            .and_then(toml::Value::as_str)
            .map(ToString::to_string);
        let provider = spec
            .get("provider")
            .and_then(toml::Value::as_str)
            .map(ToString::to_string);
        let version = spec
            .get("version")
            .and_then(toml::Value::as_str)
            .map(ToString::to_string);
        let output_format = spec
            .get("output_format")
            .and_then(toml::Value::as_str)
            .map(ToString::to_string);
        let privacy_tier = spec
            .get("privacy_tier")
            .and_then(toml::Value::as_str)
            .map(ToString::to_string);
        let jurisdiction = spec
            .get("jurisdiction")
            .and_then(toml::Value::as_str)
            .map(ToString::to_string);
        let latency_tier = spec
            .get("latency_tier")
            .and_then(toml::Value::as_str)
            .map(ToString::to_string);
        let context_window =
            parse_optional_u64_field(path, name, "context_window", spec.get("context_window"))?;
        let structured_output = parse_bool_field(spec.get("structured_output"));
        let tool_calling = parse_bool_field(spec.get("tool_calling"));
        let embeddings = parse_bool_field(spec.get("embeddings"));
        let multimodal = parse_string_list_field(path, name, "multimodal", spec.get("multimodal"))?;
        let task_capabilities = parse_string_list_field(
            path,
            name,
            "task_capabilities",
            spec.get("task_capabilities"),
        )?;
        let fall_back_to = parse_string_list_field(path, name, "fall_back_to", spec.get("fall_back_to"))?;
        let price = parse_price(path, name, spec)?;
        let (cache_read, cache_write) = parse_cache_prices(path, name, spec, price.is_some())?;
        let batch = parse_batch_prices(path, name, spec, price.is_some())?;
        // A catalog entry is named as its provider knows it.
        let image_token_ceiling = corvid_ast::image_token_ceiling(provider.as_deref(), name);
        catalog.register(RegisteredModel {
            name: name.clone(),
            provider,
            capability,
            version,
            output_format,
            privacy_tier,
            jurisdiction,
            latency_tier,
            context_window,
            structured_output,
            tool_calling,
            embeddings,
            multimodal,
            task_capabilities,
            cost_per_token_in: price.map_or(0.0, |(input, _)| input),
            cost_per_token_out: price.map_or(0.0, |(_, output)| output),
            priced: price.is_some(),
            cost_per_cache_read_token: cache_read,
            cost_per_cache_write_token: cache_write,
            cost_per_batch_token: batch,
            fall_back_to,
            image_token_ceiling,
        });
    }
    check_fall_back_to(path, &catalog)?;
    Ok(catalog)
}

/// Every declared fallback names a model in the catalog, other than its own,
/// that keeps what the model declares it needs. One that does not is refused
/// when the catalog is read, never skipped when a call fails.
fn check_fall_back_to(path: &Path, catalog: &ModelCatalog) -> Result<(), RuntimeError> {
    let refuse = |message: String| RuntimeError::ModelCatalogParse { path: path.to_path_buf(), message };
    for model in catalog.models.values() {
        for name in &model.fall_back_to {
            if name == &model.name {
                return Err(refuse(format!("model `{}` names itself in `fall_back_to`", model.name)));
            }
            let Some(fallback) = catalog.get(name) else {
                return Err(refuse(format!("model `{}` falls back to `{name}`, which is not a model in `[llm.models]`", model.name)));
            };
            if let Err(reason) = model_is_compatible_fallback(model, fallback) {
                return Err(refuse(format!("model `{}` cannot fall back to {reason}, which it declares it needs", model.name)));
            }
        }
    }
    Ok(())
}

fn parse_optional_u64_field(
    path: &Path,
    model_name: &str,
    field: &str,
    value: Option<&toml::Value>,
) -> Result<Option<u64>, RuntimeError> {
    let Some(value) = value else {
        return Ok(None);
    };
    match value {
        toml::Value::Integer(value) if *value >= 0 => Ok(Some(*value as u64)),
        other => Err(RuntimeError::ModelCatalogParse {
            path: path.to_path_buf(),
            message: format!(
                "model `{model_name}` field `{field}` must be a non-negative integer, got `{other}`"
            ),
        }),
    }
}

fn parse_bool_field(value: Option<&toml::Value>) -> bool {
    value.and_then(toml::Value::as_bool).unwrap_or(false)
}

fn parse_string_list_field(
    path: &Path,
    model_name: &str,
    field: &str,
    value: Option<&toml::Value>,
) -> Result<Vec<String>, RuntimeError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(values) = value.as_array() else {
        return Err(RuntimeError::ModelCatalogParse {
            path: path.to_path_buf(),
            message: format!("model `{model_name}` field `{field}` must be a string list"),
        });
    };
    values
        .iter()
        .map(|value| {
            value.as_str().map(ToString::to_string).ok_or_else(|| {
                RuntimeError::ModelCatalogParse {
                    path: path.to_path_buf(),
                    message: format!(
                        "model `{model_name}` field `{field}` must contain only strings"
                    ),
                }
            })
        })
        .collect()
}

/// A table's cache prices per token (AI breadth B6c), from
/// `cache_read_cost_per_million` and `cache_write_cost_per_million`. A cache
/// price prices part of a call's prompt, so it needs the model's input and
/// output prices beside it.
fn parse_cache_prices(
    path: &Path,
    model_name: &str,
    spec: &toml::value::Table,
    priced: bool,
) -> Result<(Option<f64>, Option<f64>), RuntimeError> {
    let refuse = |message: String| RuntimeError::ModelCatalogParse { path: path.to_path_buf(), message };
    let read = |field: &str| -> Result<Option<f64>, RuntimeError> {
        let Some(value) = spec.get(field) else { return Ok(None) };
        let amount = parse_cost_field(path, model_name, Some(value))?;
        if !(amount.is_finite() && amount >= 0.0) {
            return Err(refuse(format!("model `{model_name}`: `{field}` is a dollar amount of zero or more")));
        }
        if !priced {
            return Err(refuse(format!(
                "model `{model_name}` gives `{field}` without `{}` and `{}`: a cache price prices part of a call's prompt, so the model needs its prices too",
                corvid_ast::MODEL_INPUT_PRICE_FIELD,
                corvid_ast::MODEL_OUTPUT_PRICE_FIELD
            )));
        }
        Ok(Some(amount / corvid_ast::TOKENS_PER_PRICE))
    };
    Ok((read(corvid_ast::MODEL_CACHE_READ_PRICE_FIELD)?, read(corvid_ast::MODEL_CACHE_WRITE_PRICE_FIELD)?))
}

/// A table's batch prices per token (batch requests BR-3), as a `model`
/// declaration writes them: both or neither, and only with the ordinary
/// prices.
fn parse_batch_prices(
    path: &Path,
    model_name: &str,
    spec: &toml::value::Table,
    priced: bool,
) -> Result<Option<(f64, f64)>, RuntimeError> {
    let refuse = |message: String| RuntimeError::ModelCatalogParse { path: path.to_path_buf(), message };
    let read = |field: &str| -> Result<Option<f64>, RuntimeError> {
        let Some(value) = spec.get(field) else { return Ok(None) };
        let amount = parse_cost_field(path, model_name, Some(value))?;
        if !(amount.is_finite() && amount >= 0.0) {
            return Err(refuse(format!("model `{model_name}`: `{field}` is a dollar amount of zero or more")));
        }
        Ok(Some(amount / corvid_ast::TOKENS_PER_PRICE))
    };
    let input = read(corvid_ast::MODEL_BATCH_INPUT_PRICE_FIELD)?;
    let output = read(corvid_ast::MODEL_BATCH_OUTPUT_PRICE_FIELD)?;
    match (input, output) {
        (None, None) => Ok(None),
        (Some(_), Some(_)) if !priced => Err(refuse(format!(
            "model `{model_name}` gives batch prices without `{}` and `{}`: the model needs its ordinary prices too",
            corvid_ast::MODEL_INPUT_PRICE_FIELD,
            corvid_ast::MODEL_OUTPUT_PRICE_FIELD
        ))),
        (Some(input), Some(output)) => Ok(Some((input, output))),
        (given, _) => {
            let (present, missing) = if given.is_some() {
                (corvid_ast::MODEL_BATCH_INPUT_PRICE_FIELD, corvid_ast::MODEL_BATCH_OUTPUT_PRICE_FIELD)
            } else {
                (corvid_ast::MODEL_BATCH_OUTPUT_PRICE_FIELD, corvid_ast::MODEL_BATCH_INPUT_PRICE_FIELD)
            };
            Err(refuse(format!("model `{model_name}` gives `{present}` without `{missing}`: a batch call is priced by both its prompt and its completion tokens")))
        }
    }
}

/// A table's price per token, from its price per million tokens, as a
/// `model` declaration writes it: both fields or neither. The retired
/// per-token names are refused, naming what to write, so a price written the
/// old way never silently costs $0.
fn parse_price(path: &Path, model_name: &str, spec: &toml::value::Table) -> Result<Option<(f64, f64)>, RuntimeError> {
    let refuse = |message: String| RuntimeError::ModelCatalogParse { path: path.to_path_buf(), message };
    for retired in ["cost_per_token_in", "cost_per_token_out"] {
        if let Some(value) = spec.get(retired) {
            let per_token = parse_cost_field(path, model_name, Some(value)).ok();
            let hint = corvid_ast::retired_model_price_hint(retired, per_token).unwrap_or_default();
            return Err(refuse(format!("model `{model_name}`: {hint}")));
        }
    }
    let input = spec.get(corvid_ast::MODEL_INPUT_PRICE_FIELD).map(|value| parse_cost_field(path, model_name, Some(value))).transpose()?;
    let output = spec.get(corvid_ast::MODEL_OUTPUT_PRICE_FIELD).map(|value| parse_cost_field(path, model_name, Some(value))).transpose()?;
    match (input, output) {
        (Some(input), Some(output)) => {
            if !(input.is_finite() && input >= 0.0 && output.is_finite() && output >= 0.0) {
                return Err(refuse(format!("model `{model_name}`: a price is a dollar amount of zero or more")));
            }
            Ok(Some((input / corvid_ast::TOKENS_PER_PRICE, output / corvid_ast::TOKENS_PER_PRICE)))
        }
        (None, None) => Ok(None),
        (Some(_), None) | (None, Some(_)) => Err(refuse(format!(
            "model `{model_name}` gives one price: a call is priced by both its prompt and its completion tokens, so give `{}` and `{}`",
            corvid_ast::MODEL_INPUT_PRICE_FIELD,
            corvid_ast::MODEL_OUTPUT_PRICE_FIELD
        ))),
    }
}

fn parse_cost_field(
    path: &Path,
    model_name: &str,
    value: Option<&toml::Value>,
) -> Result<f64, RuntimeError> {
    let Some(value) = value else {
        return Ok(0.0);
    };
    match value {
        toml::Value::Float(value) => Ok(*value),
        toml::Value::Integer(value) => Ok(*value as f64),
        toml::Value::String(value) => parse_cost_string(value).ok_or_else(|| RuntimeError::ModelCatalogParse {
            path: path.to_path_buf(),
            message: format!(
                "model `{model_name}` field must be a number or `$...` string, got `{value}`"
            ),
        }),
        other => Err(RuntimeError::ModelCatalogParse {
            path: path.to_path_buf(),
            message: format!("unsupported cost value for model `{model_name}`: {other}"),
        }),
    }
}

fn parse_cost_string(value: &str) -> Option<f64> {
    value
        .strip_prefix('$')
        .unwrap_or(value)
        .parse::<f64>()
        .ok()
}


/// Whether `candidate` keeps what `primary` declares it needs, so a failed
/// call that moves to it keeps the same capability, output format, privacy
/// tier, jurisdiction, features and context. The reason when it does not.
/// A declared fallback may share the primary's provider: the author chose
/// it.
fn model_is_compatible_fallback(primary: &RegisteredModel, candidate: &RegisteredModel) -> Result<(), String> {
    let refuse = |what: String| Err(format!("`{}` {what}", candidate.name));
    if let Some(required) = primary.capability.as_deref() {
        if !capability_satisfies(candidate.capability.as_deref(), required) {
            return refuse(format!("does not have the capability `{required}`"));
        }
    }
    if primary.output_format.is_some() && primary.output_format != candidate.output_format {
        return refuse(format!("does not answer in the output format `{}`", primary.output_format.as_deref().unwrap_or_default()));
    }
    if primary.privacy_tier.is_some() && primary.privacy_tier != candidate.privacy_tier {
        return refuse(format!("is not of the privacy tier `{}`", primary.privacy_tier.as_deref().unwrap_or_default()));
    }
    if primary.jurisdiction.is_some() && primary.jurisdiction != candidate.jurisdiction {
        return refuse(format!("is not in the jurisdiction `{}`", primary.jurisdiction.as_deref().unwrap_or_default()));
    }
    if primary.structured_output && !candidate.structured_output {
        return refuse("does not give structured output".into());
    }
    if primary.tool_calling && !candidate.tool_calling {
        return refuse("does not call tools".into());
    }
    if primary.embeddings && !candidate.embeddings {
        return refuse("does not embed".into());
    }
    if let Some(required_context) = primary.context_window {
        if candidate.context_window.unwrap_or(0) < required_context {
            return refuse(format!("has a context window smaller than {required_context} tokens"));
        }
    }
    if let Some(tag) = primary.multimodal.iter().find(|tag| !candidate.multimodal.contains(tag)) {
        return refuse(format!("does not take `{tag}` input"));
    }
    if let Some(tag) = primary.task_capabilities.iter().find(|tag| !candidate.task_capabilities.contains(tag)) {
        return refuse(format!("does not do `{tag}`"));
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_models_from_llm_models_tables() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("corvid.toml");
        std::fs::write(
            &path,
            r#"
[llm.models.haiku]
provider = "anthropic"
capability = "basic"
version = "2024-10-22"
output_format = "strict_json"
privacy_tier = "hosted"
jurisdiction = "US"
latency_tier = "low"
context_window = 200000
structured_output = true
tool_calling = true
embeddings = false
multimodal = ["text", "image"]
task_capabilities = ["classification", "extraction"]
input_cost_per_million = "$0.25"
output_cost_per_million = 1.25

[llm.models.opus]
capability = "expert"
input_cost_per_million = 15
output_cost_per_million = 75
"#,
        )
        .unwrap();

        let catalog = ModelCatalog::load_from_path(&path)
            .unwrap()
            .expect("catalog");
        assert_eq!(
            catalog.get("haiku").unwrap().provider.as_deref(),
            Some("anthropic")
        );
        assert_eq!(catalog.get("haiku").unwrap().capability.as_deref(), Some("basic"));
        assert_eq!(
            catalog.get("haiku").unwrap().version.as_deref(),
            Some("2024-10-22")
        );
        assert_eq!(
            catalog.get("haiku").unwrap().output_format.as_deref(),
            Some("strict_json")
        );
        assert_eq!(
            catalog.get("haiku").unwrap().privacy_tier.as_deref(),
            Some("hosted")
        );
        assert_eq!(
            catalog.get("haiku").unwrap().jurisdiction.as_deref(),
            Some("US")
        );
        assert_eq!(
            catalog.get("haiku").unwrap().latency_tier.as_deref(),
            Some("low")
        );
        assert_eq!(catalog.get("haiku").unwrap().context_window, Some(200000));
        assert!(catalog.get("haiku").unwrap().structured_output);
        assert!(catalog.get("haiku").unwrap().tool_calling);
        assert!(!catalog.get("haiku").unwrap().embeddings);
        assert_eq!(
            catalog.get("haiku").unwrap().multimodal,
            vec!["text".to_string(), "image".to_string()]
        );
        assert_eq!(
            catalog.get("haiku").unwrap().task_capabilities,
            vec!["classification".to_string(), "extraction".to_string()]
        );
        assert!((catalog.get("haiku").unwrap().cost_per_token_in - 0.00000025).abs() < 1e-12);
        assert!((catalog.get("opus").unwrap().cost_per_token_in - 0.000015).abs() < 1e-12);
    }

    #[test]
    fn chooses_cheapest_model_satisfying_capability() {
        let mut catalog = ModelCatalog::new();
        catalog.register(
            RegisteredModel::new("cheap-basic")
                .capability("basic")
                .cost_per_token_in(0.000001)
                .cost_per_token_out(0.000002),
        );
        catalog.register(
            RegisteredModel::new("cheap-expert")
                .provider("openai")
                .capability("expert")
                .privacy_tier("hosted")
                .jurisdiction("US")
                .context_window(128000)
                .structured_output(true)
                .task_capabilities(["classification", "ranking"])
                .cost_per_token_in(0.000002)
                .cost_per_token_out(0.000002),
        );
        catalog.register(
            RegisteredModel::new("expensive-expert")
                .capability("expert")
                .cost_per_token_in(0.00001)
                .cost_per_token_out(0.00001),
        );

        let selected = catalog
            .select_cheapest_by_capability("expert", 100, 50)
            .unwrap();
        assert_eq!(selected.model, "cheap-expert");
        assert_eq!(selected.capability_picked.as_deref(), Some("expert"));
        assert_eq!(selected.provider.as_deref(), Some("openai"));
        assert_eq!(selected.privacy_tier.as_deref(), Some("hosted"));
        assert_eq!(selected.jurisdiction.as_deref(), Some("US"));
        assert_eq!(selected.context_window, Some(128000));
        assert!(selected.structured_output);
        assert_eq!(
            selected.task_capabilities,
            vec!["classification".to_string(), "ranking".to_string()]
        );
    }

    #[test]
    fn chooses_cheapest_model_satisfying_output_format() {
        let mut catalog = ModelCatalog::new();
        catalog.register(
            RegisteredModel::new("markdown")
                .capability("expert")
                .output_format("markdown_strict")
                .cost_per_token_in(0.000001),
        );
        catalog.register(
            RegisteredModel::new("json-expensive")
                .capability("expert")
                .output_format("strict_json")
                .cost_per_token_in(0.000010),
        );
        catalog.register(
            RegisteredModel::new("json-cheap")
                .capability("standard")
                .output_format("strict_json")
                .cost_per_token_in(0.000002),
        );

        let selected = catalog
            .select_cheapest_by_requirements(None, Some("strict_json"), 100, 0)
            .unwrap();
        assert_eq!(selected.model, "json-cheap");
        assert_eq!(selected.output_format_picked.as_deref(), Some("strict_json"));
    }

    #[test]
    fn no_eligible_model_reports_requirement_and_available_models() {
        let mut catalog = ModelCatalog::new();
        catalog.register(RegisteredModel::new("cheap").capability("basic"));

        let err = catalog
            .select_cheapest_by_capability("expert", 10, 10)
            .unwrap_err();
        match err {
            RuntimeError::NoEligibleModel {
                required_capability,
                required_output_format,
                available_models,
            } => {
                assert_eq!(required_capability, "expert");
                assert_eq!(required_output_format, None);
                assert_eq!(available_models, vec!["cheap".to_string()]);
            }
            other => panic!("expected NoEligibleModel, got {other:?}"),
        }
    }

    fn catalog_error(body: &str) -> String {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("corvid.toml");
        std::fs::write(&path, body).unwrap();
        match ModelCatalog::load_from_path(&path) {
            Err(RuntimeError::ModelCatalogParse { message, .. }) => message,
            other => panic!("expected a catalog error, got {other:?}"),
        }
    }

    /// The per-token names are refused with the per-million amount to write,
    /// never read as $0 (model prices MP-1).
    #[test]
    fn a_retired_per_token_price_is_refused_with_the_amount_to_write() {
        let message = catalog_error("[llm.models.haiku]\ncost_per_token_in = \"$0.00000025\"\n");
        assert!(message.contains("input_cost_per_million") && message.contains("$0.25"), "{message}");
    }

    #[test]
    fn a_catalog_price_needs_its_pair() {
        let message = catalog_error("[llm.models.haiku]\ninput_cost_per_million = \"$0.25\"\n");
        assert!(message.contains("output_cost_per_million"), "{message}");
    }

    #[test]
    fn a_catalog_entry_without_a_price_is_unpriced_not_free() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("corvid.toml");
        std::fs::write(&path, "[llm.models.haiku]\ncapability = \"basic\"\n").unwrap();
        let catalog = ModelCatalog::load_from_path(&path).unwrap().unwrap();
        assert!(!catalog.get("haiku").unwrap().priced);
    }

    /// Cache prices per million tokens (AI breadth B6c), read per token,
    /// and refused without the model's input and output prices.
    #[test]
    fn a_catalog_entry_reads_its_cache_prices() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("corvid.toml");
        std::fs::write(
            &path,
            "[llm.models.haiku]\ninput_cost_per_million = 1.0\noutput_cost_per_million = 5.0\ncache_read_cost_per_million = \"$0.10\"\ncache_write_cost_per_million = 1.25\n",
        )
        .unwrap();
        let catalog = ModelCatalog::load_from_path(&path).unwrap().unwrap();
        let haiku = catalog.get("haiku").unwrap();
        assert!((haiku.cost_per_cache_read_token.unwrap() - 0.0000001).abs() < 1e-15);
        assert!((haiku.cost_per_cache_write_token.unwrap() - 0.00000125).abs() < 1e-15);

        std::fs::write(&path, "[llm.models.haiku]\ncache_write_cost_per_million = 1.25\n").unwrap();
        let error = ModelCatalog::load_from_path(&path).unwrap_err().to_string();
        assert!(error.contains("prices part of a call's prompt"), "{error}");
    }

    #[test]
    fn describe_named_model_uses_catalog_metadata_when_present() {
        let mut catalog = ModelCatalog::new();
        catalog.register(
            RegisteredModel::new("opus")
                .capability("expert")
                .cost_per_token_in(0.1)
                .cost_per_token_out(0.2),
        );

        let selection = catalog.describe_named_model("opus", 2, 3);
        assert_eq!(selection.model, "opus");
        assert_eq!(selection.capability_picked.as_deref(), Some("expert"));
        assert_eq!(selection.version, None);
        assert_eq!(selection.output_format_picked, None);
        assert!((selection.cost_estimate - 0.8).abs() < 1e-12);
    }

    #[test]
    fn describe_named_model_falls_back_when_model_is_not_registered() {
        let selection = ModelCatalog::new().describe_named_model("custom", 10, 10);
        assert_eq!(selection.model, "custom");
        assert_eq!(selection.capability_picked, None);
        assert_eq!(selection.cost_estimate, 0.0);
    }

    #[test]
    fn a_failed_call_moves_only_to_the_declared_fallbacks_in_their_order_and_within_its_needs() {
        let mut catalog = ModelCatalog::new();
        catalog.register(
            RegisteredModel::new("primary")
                .fall_back_to(["wrong-jurisdiction", "fallback-expensive", "same-provider", "fallback-cheap"])
                .provider("openai")
                .capability("standard")
                .output_format("strict_json")
                .privacy_tier("hosted")
                .jurisdiction("US")
                .context_window(128000)
                .structured_output(true)
                .tool_calling(true)
                .multimodal(["text"])
                .task_capabilities(["classification"])
                .cost_per_token_in(0.000002),
        );
        catalog.register(
            RegisteredModel::new("fallback-expensive")
                .provider("anthropic")
                .capability("expert")
                .output_format("strict_json")
                .privacy_tier("hosted")
                .jurisdiction("US")
                .context_window(200000)
                .structured_output(true)
                .tool_calling(true)
                .multimodal(["text", "image"])
                .task_capabilities(["classification", "ranking"])
                .cost_per_token_in(0.000020),
        );
        catalog.register(
            RegisteredModel::new("fallback-cheap")
                .provider("gemini")
                .capability("standard")
                .output_format("strict_json")
                .privacy_tier("hosted")
                .jurisdiction("US")
                .context_window(128000)
                .structured_output(true)
                .tool_calling(true)
                .multimodal(["text"])
                .task_capabilities(["classification"])
                .cost_per_token_in(0.000001),
        );
        catalog.register(
            RegisteredModel::new("same-provider")
                .provider("openai")
                .capability("expert")
                .output_format("strict_json")
                .privacy_tier("hosted")
                .jurisdiction("US")
                .context_window(200000)
                .structured_output(true)
                .tool_calling(true)
                .multimodal(["text"])
                .task_capabilities(["classification"])
                .cost_per_token_in(0.0000001),
        );
        catalog.register(
            RegisteredModel::new("wrong-jurisdiction")
                .provider("ollama")
                .capability("expert")
                .output_format("strict_json")
                .privacy_tier("hosted")
                .jurisdiction("EU")
                .context_window(200000)
                .structured_output(true)
                .tool_calling(true)
                .multimodal(["text"])
                .task_capabilities(["classification"])
                .cost_per_token_in(0.0000001),
        );

        let fallbacks = catalog.fallbacks_of("primary");
        let names: Vec<_> = fallbacks
            .into_iter()
            .map(|fallback| fallback.name.clone())
            .collect();
        // The declared order, not the cheapest first; a declared model of the
        // same provider is the author's choice; one outside the primary's
        // jurisdiction never.
        assert_eq!(names, vec!["fallback-expensive", "same-provider", "fallback-cheap"]);
    }

    /// A model that declares no fallback is never moved: where a person's
    /// prompt goes is the author's choice.
    #[test]
    fn an_undeclared_failover_does_not_happen() {
        let mut catalog = ModelCatalog::new();
        catalog.register(RegisteredModel::new("primary").provider("openai"));
        catalog.register(RegisteredModel::new("anything").provider("anthropic"));
        assert!(catalog.fallbacks_of("primary").is_empty());
    }

    /// A declared fallback that is not a model, or that breaks what the
    /// model declares it needs, is refused when the catalog is read.
    #[test]
    fn a_fallback_that_cannot_be_used_is_refused_when_the_catalog_is_read() {
        let read = |text: &str| parse_catalog_toml(Path::new("corvid.toml"), toml::from_str(text).unwrap()).map(|_| ()).map_err(|e| e.to_string());
        let unknown = read("[llm.models.primary]\nfall_back_to = [\"backup\"]\n").unwrap_err();
        assert!(unknown.contains("`backup`") && unknown.contains("not a model"), "{unknown}");
        let abroad = read(
            "[llm.models.primary]\njurisdiction = \"EU\"\nfall_back_to = [\"backup\"]\n\n[llm.models.backup]\njurisdiction = \"US\"\n",
        )
        .unwrap_err();
        assert!(abroad.contains("`backup` is not in the jurisdiction `EU`"), "{abroad}");
        assert!(read("[llm.models.primary]\njurisdiction = \"EU\"\nfall_back_to = [\"backup\"]\n\n[llm.models.backup]\njurisdiction = \"EU\"\n").is_ok());
    }
}
