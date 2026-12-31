use crate::errors::{InterpError, InterpErrorKind};
use crate::interp::Interpreter;
use crate::step::{StepAction, StepEvent};
use crate::value::Value;
use corvid_ast::Span;
use corvid_ir::{IrEnsembleWeighting, IrPrompt};
use corvid_runtime::LlmRequest;
use tokio::task::JoinSet;

use super::{PromptCallResult, DEFAULT_COMPLETION_TOKEN_ESTIMATE};

impl<'ir> Interpreter<'ir> {
    pub(super) async fn dispatch_ensemble_prompt(
        &mut self,
        prompt: &'ir IrPrompt,
        callee_name: &str,
        arg_values: &[Value],
        rendered: String,
        span: Span,
    ) -> Result<PromptCallResult, InterpError> {
        let spec = prompt
            .ensemble
            .as_ref()
            .expect("ensemble prompt strategy must be present");
        if self.should_yield_boundary() {
            let action = self
                .maybe_yield(StepEvent::BeforePromptCall {
                    prompt_name: callee_name.to_string(),
                    rendered: rendered.clone(),
                    model: None,
                    input_confidence: super::super::effect_compose::composed_confidence(arg_values),
                    span,
                    env: self.env_snapshot(),
                })
                .await?;
            if let StepAction::Override(val) = action {
                let value =
                    self.whole_answer_value(&prompt.return_ty, val).map_err(|e| {
                        InterpError::new(
                            InterpErrorKind::Marshal(format!(
                                "prompt `{callee_name}` override: {e}"
                            )),
                            span,
                        )
                    })?;
                return Ok(PromptCallResult {
                    confidence: super::super::effect_compose::prompt_effective_confidence(
                        prompt, &value,
                    ),
                    tokens: super::super::effect_compose::estimate_tokens(
                        &self.answer_model_json(&value, &prompt.return_ty, span)?.to_string(),
                    ),
                    cost: prompt.effect_cost,
                    value,
                    cost_charged: false,
                });
            }
        }

        let prompt_tokens = corvid_runtime::PromptSize::new(super::super::effect_compose::estimate_tokens(&rendered), super::images_sent(prompt, arg_values, &self.types_by_id));
        let completion_tokens = prompt
            .max_tokens
            .unwrap_or(DEFAULT_COMPLETION_TOKEN_ESTIMATE);
        let output_schema = crate::schema::prompt_output_schema(&prompt.return_ty, &self.types_by_id);
        let json_args = self.model_args(prompt, arg_values, span)?;

        let mut requests = Vec::with_capacity(spec.models.len());
        for member in &spec.models {
            let selected_model = self.select_named_prompt_model(
                callee_name,
                &member.name,
                prompt.output_format_required.as_deref(),
                prompt_tokens,
                completion_tokens,
                None,
                None,
                span,
            )?;
            requests.push((
                selected_model.clone(),
                LlmRequest {
                    output_type: corvid_prompt_format::prompt_reply_type_name(&prompt.return_ty, &self.types_by_id),
                    cache_point: super::cache_point_for(prompt),
                    declared_in: prompt.declared_in.clone(),
                    prompt: callee_name.to_string(),
                    model: selected_model.clone(),
                    rendered: rendered.clone(),
                    args: json_args.clone(),
                    output_schema: output_schema.clone(),
                    sampling: self.resolve_sampling(prompt, &selected_model),
            messages: super::render_messages(prompt, arg_values, &rendered, &self.types_by_id),
                },
            ));
        }

        for (model_name, _) in &requests {
            self.require_price_under_budget(model_name, true, span)?;
        }
        let ensemble_start = std::time::Instant::now();
        let mut join_set = JoinSet::new();
        for (index, (model_name, req)) in requests.into_iter().enumerate() {
            let runtime = self.runtime.clone();
            let cacheable = prompt.cacheable;
            join_set.spawn(async move {
                let response = runtime.call_llm_cacheable(req, cacheable).await;
                (index, model_name, response)
            });
        }

        let mut member_results: Vec<Option<(String, PromptCallResult)>> =
            (0..spec.models.len()).map(|_| None).collect();
        while let Some(joined) = join_set.join_next().await {
            let (index, model_name, response) = joined.map_err(|err| {
                InterpError::new(
                    InterpErrorKind::Other(format!(
                        "ensemble task for prompt `{callee_name}` failed: {err}"
                    )),
                    span,
                )
            })?;
            let response =
                response.map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            let recorded_from = response.recorded_from;
            let charged_model = response.answered_by.unwrap_or_else(|| model_name.clone());
            let result = self
                .decode_prompt_response(
                    prompt,
                    callee_name,
                    arg_values,
                    &rendered,
                    &model_name,
                    &charged_model,
                    response.value,
                    response.usage,
                    response.from_cache,
                    response.confidence,
                    response.calibration.map(|c| c.actual_correct),
                    span,
                )
                .map_err(|refused| super::cost::naming_the_recorded_answer(refused, callee_name, recorded_from.as_ref()))?;
            member_results[index] = Some((model_name, result));
        }

        let member_results: Vec<(String, PromptCallResult)> = member_results
            .into_iter()
            .map(|entry| entry.expect("ensemble member result missing"))
            .collect();
        let members: Vec<String> = member_results
            .iter()
            .map(|(model, _)| model.clone())
            .collect();
        // Each answer as the vote reads it: a text as itself, any other
        // answer as its public JSON, the form native code writes too, so
        // both tiers vote on and record the same texts.
        let mut results: Vec<String> = Vec::with_capacity(member_results.len());
        for (_, result) in &member_results {
            results.push(match self.answer_model_json(&result.value, &prompt.return_ty, span)? {
                serde_json::Value::String(text) => text,
                other => other.to_string(),
            });
        }
        // The vote and its record are the runtime's, which native code
        // calls too.
        let weighted = matches!(spec.weighting, Some(IrEnsembleWeighting::AccuracyHistory));
        let (vote, weights) = self.runtime.ensemble_vote(callee_name, &members, &results, weighted);
        let mut total_cost = member_results
            .iter()
            .try_fold(super::super::Decimal::ZERO, |total, (_, result)| super::super::add_spend(total, result.cost, span))?;
        // What the answer measures is the runtime's rule, which native
        // code calls too.
        let measures: Vec<(f64, u64)> = member_results.iter().map(|(_, result)| (result.confidence, result.tokens)).collect();
        let combined_confidence = corvid_runtime::ensemble_measure(&measures, vote.agreement_rate, None).confidence;
        let mut escalated = None;
        let disagreed = vote.agreement_rate < 1.0 - f64::EPSILON;
        let mut escalated_to = None;
        let (winner_value, final_confidence) = if disagreed {
            if let Some(escalation) = &spec.disagreement_escalation {
                let selected_model = self.select_named_prompt_model(
                    callee_name,
                    &escalation.name,
                    prompt.output_format_required.as_deref(),
                    prompt_tokens,
                    completion_tokens,
                    None,
                    None,
                    span,
                )?;
                self.require_price_under_budget(&selected_model, true, span)?;
                let response = self
                    .runtime
                    .call_llm_cacheable(
                        LlmRequest {
                            output_type: corvid_prompt_format::prompt_reply_type_name(&prompt.return_ty, &self.types_by_id),
                            cache_point: super::cache_point_for(prompt),
                            declared_in: prompt.declared_in.clone(),
                            prompt: callee_name.to_string(),
                            model: selected_model.clone(),
                            rendered: rendered.clone(),
                            args: json_args.clone(),
                            output_schema: output_schema.clone(),
                            sampling: self.resolve_sampling(prompt, &selected_model),
            messages: super::render_messages(prompt, arg_values, &rendered, &self.types_by_id),
                        },
                        prompt.cacheable,
                    )
                    .await
                    .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
                let recorded_from = response.recorded_from;
                let charged_model = response.answered_by.unwrap_or_else(|| selected_model.clone());
                let result = self
                    .decode_prompt_response(
                        prompt,
                        callee_name,
                        arg_values,
                        &rendered,
                        &selected_model,
                        &charged_model,
                        response.value,
                        response.usage,
                        response.from_cache,
                        response.confidence,
                        response.calibration.map(|c| c.actual_correct),
                        span,
                    )
                    .map_err(|refused| super::cost::naming_the_recorded_answer(refused, callee_name, recorded_from.as_ref()))?;
                total_cost = super::super::add_spend(total_cost, result.cost, span)?;
                escalated = Some((result.confidence, result.tokens));
                escalated_to = Some(selected_model);
                (result.value, result.confidence)
            } else {
                let winner_index = results
                    .iter()
                    .position(|result| result == &vote.winner)
                    .expect("winner must be one of the results");
                (
                    super::super::effect_compose::with_value_confidence(
                        member_results[winner_index].1.value.clone(),
                        combined_confidence,
                    ),
                    combined_confidence,
                )
            }
        } else {
            let winner_index = results
                .iter()
                .position(|result| result == &vote.winner)
                .expect("winner must be one of the results");
            (
                super::super::effect_compose::with_value_confidence(
                    member_results[winner_index].1.value.clone(),
                    combined_confidence,
                ),
                combined_confidence,
            )
        };

        self.runtime.record_ensemble_vote(callee_name, members, results.clone(), &vote, weights, escalated_to.clone());

        if self.should_yield_boundary() {
            let action = self
                .maybe_yield(StepEvent::AfterPromptCall {
                    prompt_name: callee_name.to_string(),
                    result: self.recorded_answer_json(&winner_value, &prompt.return_ty, span)?,
                    result_confidence: final_confidence,
                    elapsed_ms: ensemble_start.elapsed().as_millis() as u64,
                    span,
                })
                .await?;
            if let StepAction::Override(val) = action {
                let value =
                    self.whole_answer_value(&prompt.return_ty, val).map_err(|e| {
                        InterpError::new(
                            InterpErrorKind::Marshal(format!(
                                "prompt `{callee_name}` override: {e}"
                            )),
                            span,
                        )
                    })?;
                return Ok(PromptCallResult {
                    confidence: super::super::effect_compose::prompt_effective_confidence(
                        prompt, &value,
                    ),
                    tokens: super::super::effect_compose::estimate_tokens(
                        &self.answer_model_json(&value, &prompt.return_ty, span)?.to_string(),
                    ),
                    cost: total_cost,
                    value,
                    cost_charged: false,
                });
            }
        }

        Ok(PromptCallResult {
            value: winner_value,
            cost: total_cost,
            confidence: final_confidence,
            tokens: corvid_runtime::ensemble_measure(&measures, vote.agreement_rate, escalated).tokens,
            cost_charged: false,
        })
    }
}
