//! Model catalog and provider-health methods on `Runtime`.
//!
//! These answer "what model should I use?" / "is the provider
//! healthy?" / "what version is this model?" queries that callers
//! need before invoking `call_llm`. Cheapest-by-capability and
//! cheapest-by-requirements selection consult the runtime's
//! `ModelCatalog`; provider health flows through the
//! `LlmRegistry`. `choose_rollout_variant` lives here too because
//! its rollout-sample seed feeds the same model-selection layer
//! (and is replay-deterministic via `next_rollout_sample`).

use std::sync::atomic::Ordering;

use crate::capability_contract::{
    run_capability_contracts, CapabilityContractOptions, CapabilityContractReport,
};
use crate::errors::RuntimeError;
use crate::llm::ProviderHealth;
use crate::model_declarations::ModelDeclaration;
use crate::models::{ModelCatalog, ModelSelection};

use super::Runtime;

impl Runtime {
    pub fn model_catalog(&self) -> &ModelCatalog {
        &self.model_catalog
    }

    /// Why the configured model catalog could not be read, if it could not:
    /// a runner refuses to start on it, so a broken `corvid.toml` never
    /// leaves calls priced as if it were absent (config location CL-1).
    pub fn model_catalog_error(&self) -> Option<&RuntimeError> {
        self.model_catalog_error.as_ref()
    }

    /// Make what the program declares about a model act on this runtime
    /// (model prices MP-1): a model with a provider answers to its name
    /// through that provider, an `embeds:` model embeds, and a declared
    /// price prices its calls. Both tiers start declarations through this.
    pub fn register_model_declaration(&self, declaration: &ModelDeclaration) {
        if let (Some(provider), Some(model_id)) = (&declaration.provider, &declaration.model_id) {
            self.register_declared_model(&declaration.name, provider, model_id);
            if let Some(dimension) = declaration.embeds {
                self.register_embedding_model(&declaration.name, provider, model_id, dimension);
            }
            if declaration.transcribes {
                self.register_transcription_model(&declaration.name, provider, model_id);
            }
            if let (Some(format), Some(voice)) = (&declaration.speaks, &declaration.voice) {
                self.register_speech_model(&declaration.name, provider, model_id, format, voice);
            }
            if let (Some(format), Some(size), Some(quality)) = (&declaration.draws, &declaration.size, &declaration.quality) {
                self.register_image_model(&declaration.name, provider, model_id, format, size, quality);
            }
        }
        if let Some(price) = declaration.price {
            self.declared_prices.write().unwrap().insert(declaration.name.clone(), price);
        }
        if let Some(candidate) = routing_candidate(declaration) {
            self.declared_routing.write().unwrap().register(candidate);
        }
    }

    /// The models capability routing chooses among (declared model routing
    /// DM-1): the program's declared language models, beneath the
    /// deployment's `corvid.toml` catalog. An entry of the same name in
    /// `corvid.toml` overrides the declaration; one that gives no price
    /// keeps the declared price, as a call is priced.
    pub(super) fn routing_catalog(&self) -> ModelCatalog {
        let mut merged = self.declared_routing.read().unwrap().clone();
        for name in self.model_catalog.names() {
            let Some(configured) = self.model_catalog.get(&name) else { continue };
            let mut entry = configured.clone();
            // The declaration names the model as its provider knows it; a
            // `corvid.toml` entry of the same name is the program's name.
            if let Some(declared) = merged.get(&name) {
                entry.image_token_ceiling = declared.image_token_ceiling.or(entry.image_token_ceiling);
            }
            if let (false, Some(declared)) = (entry.priced, merged.get(&name)) {
                entry.cost_per_token_in = declared.cost_per_token_in;
                entry.cost_per_token_out = declared.cost_per_token_out;
                entry.cost_per_cache_read_token = declared.cost_per_cache_read_token;
                entry.cost_per_cache_write_token = declared.cost_per_cache_write_token;
                entry.cost_per_batch_token = declared.cost_per_batch_token;
            }
            merged.register(entry);
        }
        merged
    }

    /// What a call to `model` with this usage cost, its cache reads and
    /// writes at their own prices (AI breadth B6c). A model priced by
    /// neither its declaration nor `corvid.toml` costs $0.
    ///
    /// Exact (exact money EM-1). An amount past what `Decimal` holds is an
    /// error naming the model, so it is never charged as $0.
    pub fn model_call_cost(&self, model: &str, usage: crate::llm::TokenUsage) -> Result<corvid_decimal::Decimal, RuntimeError> {
        self.model_call_cost_for(model, usage, false)
    }

    /// [`Self::model_call_cost`] for a call sent ordinarily or, with
    /// `batch`, through the provider's batch API, at the batch prices when
    /// the model declares them (batch requests BR-3).
    pub fn model_call_cost_for(&self, model: &str, usage: crate::llm::TokenUsage, batch: bool) -> Result<corvid_decimal::Decimal, RuntimeError> {
        // A configuration that could not be read prices nothing: the call
        // fails with why, never charged as if the file were absent.
        if let Some(error) = &self.model_catalog_error {
            return Err(error.clone());
        }
        match self.model_prices(model).map(|prices| if batch { prices.for_batch() } else { prices }) {
            None => Ok(corvid_decimal::Decimal::ZERO),
            Some(prices) => prices
                .cost(usage)
                .map_err(|error| RuntimeError::Other(format!("the cost of a call to `{model}` is past an exact amount: {error}"))),
        }
    }

    /// [`Self::model_call_cost`] as a number, for estimates and routing.
    fn model_call_cost_estimate(&self, model: &str, usage: crate::llm::TokenUsage) -> f64 {
        self.model_call_cost(model, usage).map_or(0.0, |cost| cost.to_float())
    }

    /// The prices a call to `model` is charged at: a `corvid.toml` price
    /// overrides the program's declared one, for a deployment.
    pub fn model_prices(&self, model: &str) -> Option<crate::CallPrices> {
        if model.is_empty() {
            return None;
        }
        if self.model_price_is_configured(model) {
            return self.model_catalog.get(model).and_then(|configured| configured.prices());
        }
        self.declared_prices.read().unwrap().get(model).and_then(|price| price.prices())
    }

    /// Whether [`Self::model_prices`] takes `model`'s price from the
    /// deployment's `corvid.toml`, over the program's declaration: what a
    /// served contract reports as `configured` (model prices MP-4b).
    pub fn model_price_is_configured(&self, model: &str) -> bool {
        self.model_catalog.get(model).is_some_and(|entry| entry.priced)
    }

    /// Prices a contract's cost bounds as this runtime charges a call: its
    /// effective prices, a `corvid.toml` override included, and its default
    /// model (model prices MP-4b). Every server that publishes a contract
    /// prices it here, so what it advertises is what it charges.
    pub fn price_contract(&self, pricing: &mut corvid_abi::contract_cost::ContractPricing) {
        use corvid_abi::contract_cost::{ModelPrices, PricedBy};
        let default_model = self.default_model().to_string();
        if !default_model.is_empty() {
            pricing.set_default_model(&default_model, self.model_provider_name(&default_model).map(str::to_string));
        }
        for model in pricing.model_names() {
            if let Some(prices) = self.model_prices(&model) {
                let priced_by = if self.model_price_is_configured(&model) { PricedBy::Configured } else { PricedBy::Declared };
                let prices = ModelPrices {
                    input_per_million: prices.input_per_million,
                    output_per_million: prices.output_per_million,
                    cache_read_per_million: prices.cache_read_per_million,
                    cache_write_per_million: prices.cache_write_per_million,
                    batch_per_million: prices.batch_per_million,
                };
                pricing.configure(&model, self.model_provider_name(&model).map(str::to_string), prices, priced_by);
            }
            // An image on this model counts at this runtime's own ceiling,
            // the one its estimate and its check after a call use.
            pricing.set_image_tokens(&model, self.image_token_ceiling(&model));
        }
    }

    /// The provider that serves `model` here, by its provider-table name.
    pub fn model_provider_name(&self, model: &str) -> Option<&'static str> {
        self.llms.serving_provider(model).map(|provider| provider.name)
    }

    pub fn provider_health(&self) -> Vec<ProviderHealth> {
        self.llms.health()
    }

    pub async fn check_model_capability_contracts(
        &self,
        options: CapabilityContractOptions,
    ) -> Result<CapabilityContractReport, RuntimeError> {
        run_capability_contracts(self, options).await
    }

    pub fn select_cheapest_model_for_capability(
        &self,
        required_capability: &str,
        prompt_tokens: impl Into<crate::models::PromptSize>,
        completion_tokens: u64,
    ) -> Result<ModelSelection, RuntimeError> {
        if let Some(err) = &self.model_catalog_error {
            return Err(err.clone());
        }
        self.routing_catalog().select_cheapest_by_capability(
            required_capability,
            prompt_tokens,
            completion_tokens,
        )
    }

    pub fn select_cheapest_model_for_requirements(
        &self,
        required_capability: Option<&str>,
        required_output_format: Option<&str>,
        prompt_tokens: impl Into<crate::models::PromptSize>,
        completion_tokens: u64,
    ) -> Result<ModelSelection, RuntimeError> {
        if let Some(err) = &self.model_catalog_error {
            return Err(err.clone());
        }
        self.routing_catalog().select_cheapest_by_requirements(
            required_capability,
            required_output_format,
            prompt_tokens,
            completion_tokens,
        )
    }

    /// Select the cheapest model that meets a prompt's `requires:` and
    /// `output_format:` and record the selection (`ModelSelected`). The
    /// interpreter and native code both select through this, so a prompt
    /// with requirements records the same event on either tier. Answers
    /// the model's name.
    pub fn select_cheapest_model_recorded(
        &self,
        prompt: &str,
        required_capability: Option<&str>,
        required_output_format: Option<&str>,
        prompt_tokens: impl Into<crate::models::PromptSize>,
        completion_tokens: u64,
    ) -> Result<String, RuntimeError> {
        let selection = self.select_cheapest_model_for_requirements(
            required_capability,
            required_output_format,
            prompt_tokens,
            completion_tokens,
        )?;
        self.tracer().emit(crate::TraceEvent::ModelSelected {
            ts_ms: crate::now_ms(),
            run_id: self.tracer().run_id().to_string(),
            prompt: prompt.to_string(),
            model: selection.model.clone(),
            model_version: selection.version,
            capability_required: selection.capability_required,
            capability_picked: selection.capability_picked,
            output_format_required: selection.output_format_required,
            output_format_picked: selection.output_format_picked,
            cost_estimate: selection.cost_estimate,
            arm_index: None,
            stage_index: None,
        });
        Ok(selection.model)
    }

    pub fn describe_named_model(
        &self,
        model_name: &str,
        prompt_tokens: impl Into<crate::models::PromptSize>,
        completion_tokens: u64,
    ) -> Result<ModelSelection, RuntimeError> {
        if let Some(err) = &self.model_catalog_error {
            return Err(err.clone());
        }
        let prompt_tokens: crate::models::PromptSize = prompt_tokens.into();
        let catalog = self.routing_catalog();
        let mut selection = catalog.describe_named_model(model_name, prompt_tokens, completion_tokens);
        let prompt_tokens = match catalog.get(model_name) {
            Some(model) => model.estimated_prompt_tokens(prompt_tokens),
            // A model named as its provider knows it, with no entry.
            None => {
                let per_image = self.image_token_ceiling(model_name).unwrap_or(0);
                prompt_tokens.text_tokens.saturating_add(prompt_tokens.images.saturating_mul(per_image))
            }
        };
        // What the call costs comes from the one place every reader asks,
        // so the budget, the ledger and the routing reports agree (model
        // prices MP-1): the catalog alone does not hold declared prices.
        selection.cost_estimate = self.model_call_cost_estimate(
            model_name,
            crate::llm::TokenUsage {
                prompt_tokens: u32::try_from(prompt_tokens).unwrap_or(u32::MAX),
                completion_tokens: u32::try_from(completion_tokens).unwrap_or(u32::MAX),
                ..Default::default()
            },
        );
        Ok(selection)
    }

    /// Select the named model for a call of `prompt`, as a route arm or a
    /// stage picks it: describe it, hold it to the prompt's required output
    /// format, and record a `ModelSelected` event with the arm or stage.
    /// The interpreter and native code both select through this, so a
    /// routed prompt records the same event on either tier.
    #[allow(clippy::too_many_arguments)]
    pub fn select_named_model_recorded(
        &self,
        prompt: &str,
        model_name: &str,
        required_output_format: Option<&str>,
        prompt_tokens: impl Into<crate::models::PromptSize>,
        completion_tokens: u64,
        arm_index: Option<usize>,
        stage_index: Option<usize>,
    ) -> Result<String, RuntimeError> {
        let selection = self.describe_named_model(model_name, prompt_tokens, completion_tokens)?;
        if let Some(required) = required_output_format {
            if selection.output_format_picked.as_deref() != Some(required) {
                return Err(RuntimeError::ModelOutputFormatMismatch {
                    prompt: prompt.to_string(),
                    model: selection.model.clone(),
                    required_output_format: required.to_string(),
                    model_output_format: selection.output_format_picked.clone(),
                });
            }
        }
        self.tracer().emit(crate::TraceEvent::ModelSelected {
            ts_ms: crate::now_ms(),
            run_id: self.tracer().run_id().to_string(),
            prompt: prompt.to_string(),
            model: selection.model.clone(),
            model_version: selection.version,
            capability_required: selection.capability_required,
            capability_picked: selection.capability_picked,
            output_format_required: required_output_format.map(ToString::to_string),
            output_format_picked: selection.output_format_picked,
            cost_estimate: selection.cost_estimate,
            arm_index,
            stage_index,
        });
        Ok(selection.model)
    }

    pub fn model_version(&self, model_name: &str) -> Option<String> {
        if model_name.is_empty() {
            return None;
        }
        self.model_catalog
            .get(model_name)
            .and_then(|model| model.version.clone())
    }

    /// Record an `ensemble` prompt's vote (`EnsembleVote`): each member's
    /// model and answer, the winner, how far the members agreed, the
    /// weights when the vote was weighted by accuracy history, and the
    /// model a disagreement was escalated to. Both tiers record through
    /// this.
    #[allow(clippy::too_many_arguments)]
    pub fn record_ensemble_vote(
        &self,
        prompt: &str,
        members: Vec<String>,
        results: Vec<String>,
        vote: &crate::ensemble::EnsembleVoteOutcome,
        weights: Option<Vec<f64>>,
        escalated_to: Option<String>,
    ) {
        let strategy = if weights.is_some() { "majority weighted_by accuracy_history" } else { "majority" };
        self.tracer().emit(crate::TraceEvent::EnsembleVote {
            ts_ms: crate::now_ms(),
            run_id: self.tracer().run_id().to_string(),
            prompt: prompt.to_string(),
            members,
            results,
            winner: vote.winner.clone(),
            agreement_rate: vote.agreement_rate,
            strategy: strategy.to_string(),
            weights,
            escalated_to,
        });
    }

    /// An `ensemble` prompt's vote over its members' answers: weighted by
    /// each member's recorded accuracy for this prompt when `weighted`
    /// (a member with no history counts fully), by plain majority
    /// otherwise. Answers the outcome and the weights used. Both tiers
    /// vote through this.
    pub fn ensemble_vote(&self, prompt: &str, members: &[String], results: &[String], weighted: bool) -> (crate::ensemble::EnsembleVoteOutcome, Option<Vec<f64>>) {
        if !weighted {
            return (crate::majority_vote(results), None);
        }
        let weights: Vec<f64> = members
            .iter()
            .map(|model| self.calibration_stats(prompt, model).map(|stats| stats.accuracy).unwrap_or(1.0))
            .collect();
        (crate::weighted_vote(results, &weights), Some(weights))
    }

    /// Read an `adversarial:` prompt's verdict and record how its pipeline
    /// ended: `AdversarialContradiction` when the adjudicator found one,
    /// then `AdversarialPipelineCompleted`. Both tiers record through
    /// this. Answers whether there was a contradiction; a verdict with no
    /// `contradiction` flag is an error.
    pub fn record_adversarial_verdict(
        &self,
        prompt: &str,
        proposed: &serde_json::Value,
        challenge: &serde_json::Value,
        verdict: &serde_json::Value,
    ) -> Result<bool, RuntimeError> {
        let contradiction = crate::contradiction_flag(prompt, verdict)?;
        if contradiction {
            self.tracer().emit(crate::TraceEvent::AdversarialContradiction {
                ts_ms: crate::now_ms(),
                run_id: self.tracer().run_id().to_string(),
                prompt: prompt.to_string(),
                proposed: crate::trace_text(proposed),
                challenge: crate::trace_text(challenge),
                verdict: verdict.clone(),
            });
        }
        self.tracer().emit(crate::TraceEvent::AdversarialPipelineCompleted {
            ts_ms: crate::now_ms(),
            run_id: self.tracer().run_id().to_string(),
            prompt: prompt.to_string(),
            contradiction,
        });
        Ok(contradiction)
    }

    /// Record that a `progressive` stage's answer fell below its threshold
    /// and the next stage is asked (`ProgressiveEscalation`). Both tiers
    /// record through this.
    pub fn record_progressive_escalation(&self, prompt: &str, from_stage: usize, confidence_observed: f64, threshold: f64) {
        self.tracer().emit(crate::TraceEvent::ProgressiveEscalation {
            ts_ms: crate::now_ms(),
            run_id: self.tracer().run_id().to_string(),
            prompt: prompt.to_string(),
            from_stage,
            to_stage: from_stage + 1,
            confidence_observed,
            threshold,
        });
    }

    /// Record that a `progressive` prompt reached its last stage after
    /// every earlier one fell short (`ProgressiveExhausted`).
    pub fn record_progressive_exhausted(&self, prompt: &str, stages: Vec<String>) {
        self.tracer().emit(crate::TraceEvent::ProgressiveExhausted {
            ts_ms: crate::now_ms(),
            run_id: self.tracer().run_id().to_string(),
            prompt: prompt.to_string(),
            stages,
        });
    }

    /// Record that a streamed prompt's answer fell below its
    /// `min_confidence` and is handed to its `escalate_to` model
    /// (`StreamUpgrade`), and answer the text that model is asked to
    /// continue from: the prompt's text, then the answer so far. The
    /// interpreter and native code both escalate through this, so the
    /// record and the request are the same on either tier.
    pub fn escalate_stream_recorded(&self, prompt: &str, to_model: &str, rendered: &str, confidence: f64, threshold: f64, partial: &serde_json::Value) -> String {
        self.tracer().emit(crate::TraceEvent::StreamUpgrade {
            ts_ms: crate::now_ms(),
            run_id: self.tracer().run_id().to_string(),
            prompt: prompt.to_string(),
            to_model: to_model.to_string(),
            confidence_observed: confidence,
            threshold,
            partial: partial.clone(),
        });
        Self::stream_continuation(rendered, partial)
    }

    /// The text a streamed prompt's `escalate_to` model is sent: the
    /// prompt's own text, then the answer the first model gave.
    pub fn stream_continuation(rendered: &str, partial: &serde_json::Value) -> String {
        format!("{rendered}\n\nContinue from partial output:\n{}", crate::adversarial::trace_text(partial))
    }

    /// Choose between a `rollout`'s variant and its baseline for one call
    /// of `prompt`, and record the choice (`AbVariantChosen`). The
    /// interpreter and native code both choose through this, so a rollout
    /// records the same event, from the same sample, on either tier.
    /// Answers the chosen model's name.
    pub fn choose_rollout_recorded<'a>(
        &self,
        prompt: &str,
        variant: &'a str,
        baseline: &'a str,
        variant_percent: f64,
    ) -> Result<&'a str, RuntimeError> {
        let chosen = if self.choose_rollout_variant(variant_percent)? { variant } else { baseline };
        self.tracer().emit(crate::TraceEvent::AbVariantChosen {
            ts_ms: crate::now_ms(),
            run_id: self.tracer().run_id().to_string(),
            prompt: prompt.to_string(),
            variant: variant.to_string(),
            baseline: baseline.to_string(),
            rollout_pct: variant_percent,
            chosen: chosen.to_string(),
        });
        Ok(chosen)
    }

    pub fn choose_rollout_variant(&self, variant_percent: f64) -> Result<bool, RuntimeError> {
        if variant_percent <= 0.0 {
            return Ok(false);
        }
        if variant_percent >= 100.0 {
            return Ok(true);
        }
        self.next_rollout_sample()
            .map(|sample| sample < (variant_percent / 100.0))
    }

    fn next_rollout_sample(&self) -> Result<f64, RuntimeError> {
        let next = if let Some(replay) = self.replay_source()? {
            let next = replay.replay_rollout_sample()?;
            self.rollout_state.store(next, Ordering::SeqCst);
            next
        } else {
            loop {
                let current = self.rollout_state.load(Ordering::Relaxed);
                let next = current
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                if self
                    .rollout_state
                    .compare_exchange(current, next, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    break next;
                }
            }
        };
        if let Some(recorder) = &self.recorder {
            recorder.emit_seed_read("rollout_cohort", next);
        }
        let mantissa = next >> 11;
        Ok(mantissa as f64 / ((1_u64 << 53) as f64))
    }
}

/// A declared model as a routing candidate: a language model with a
/// provider and the provider's id for it, with what it declares, priced by
/// its declared price. An embedding, transcription, speech or image model
/// answers no prompt, and a model with no provider has nowhere to send a
/// call, so neither is a candidate.
fn routing_candidate(declaration: &ModelDeclaration) -> Option<crate::models::RegisteredModel> {
    let provider = declaration.provider.as_ref()?;
    declaration.model_id.as_ref()?;
    let answers_prompts = declaration.embeds.is_none() && !declaration.transcribes && declaration.speaks.is_none() && declaration.draws.is_none();
    if !answers_prompts {
        return None;
    }
    let routing = &declaration.routing;
    let mut model = crate::models::RegisteredModel::new(declaration.name.clone()).provider(provider.clone());
    model.image_token_ceiling = corvid_ast::declared_image_token_ceiling(&declaration.name, Some(provider), declaration.model_id.as_deref());
    model.capability = routing.capability.clone();
    model.output_format = routing.output_format.clone();
    model.privacy_tier = routing.privacy_tier.clone();
    model.jurisdiction = routing.jurisdiction.clone();
    model.latency_tier = routing.latency_tier.clone();
    model.context_window = declaration.context_window;
    if let Some(price) = declaration.price {
        model.cost_per_token_in = price.per_token_in();
        model.cost_per_token_out = price.per_token_out();
        // Per-token numbers rank candidates; a call is charged from the
        // declaration's exact prices (`model_prices`).
        let per_token = |rate: corvid_decimal::Decimal| rate.to_float() / corvid_ast::TOKENS_PER_PRICE;
        model.cost_per_cache_read_token = price.cache_read_per_million.map(per_token);
        model.cost_per_cache_write_token = price.cache_write_per_million.map(per_token);
        model.cost_per_batch_token = price.batch_per_million.map(|(input, output)| (per_token(input), per_token(output)));
        // A declared price, not a deployment's: it prices the candidate's
        // ranking, while `model_price_is_configured` reads the catalog only.
        model.priced = true;
    }
    Some(model)
}
