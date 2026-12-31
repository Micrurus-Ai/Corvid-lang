use crate::errors::{InterpError, InterpErrorKind};
use crate::interp::Interpreter;
use crate::step::{StepAction, StepEvent};
use crate::value::{value_confidence, Value};
use corvid_ast::Span;
use corvid_ir::IrPrompt;
use corvid_runtime::{LlmRequest, RefusedBy, TokenUsage};
use corvid_types::Type;

use super::{PromptCallResult, DEFAULT_COMPLETION_TOKEN_ESTIMATE};

impl<'ir> Interpreter<'ir> {
    /// Resolve sampling parameters for a prompt call (slice 46a):
    /// per-prompt `with temperature/top_p/max_tokens` overrides
    /// beat the selected model declaration's fields; anything left
    /// `None` falls through to the adapter default.
    pub(in crate::interp) fn resolve_sampling(
        &self,
        prompt: &corvid_ir::IrPrompt,
        model_name: &str,
    ) -> corvid_runtime::llm::SamplingParams {
        let model = self.ir.models.iter().find(|m| m.name == model_name);
        let sampling = prompt.sampling(model);
        corvid_runtime::llm::SamplingParams {
            temperature: sampling.temperature,
            top_p: sampling.top_p,
            max_tokens: sampling.max_tokens,
        }
    }

    pub(super) fn select_named_prompt_model(
        &self,
        callee_name: &str,
        model_name: &str,
        required_output_format: Option<&str>,
        prompt_tokens: impl Into<corvid_runtime::PromptSize>,
        completion_tokens: u64,
        arm_index: Option<usize>,
        stage_index: Option<usize>,
        span: Span,
    ) -> Result<String, InterpError> {
        self.runtime
            .select_named_model_recorded(
                callee_name,
                model_name,
                required_output_format,
                prompt_tokens,
                completion_tokens,
                arm_index,
                stage_index,
            )
            .map_err(|err| InterpError::new(InterpErrorKind::Runtime(err), span))
    }

    pub(super) async fn select_prompt_model(
        &mut self,
        prompt: &'ir IrPrompt,
        callee_name: &str,
        rendered: &str,
        arg_values: &[Value],
        span: Span,
    ) -> Result<Option<String>, InterpError> {
        // Each candidate counts the prompt's images at its own ceiling, as
        // native code counts them.
        let prompt_tokens = corvid_runtime::PromptSize::new(super::super::effect_compose::estimate_tokens(rendered), super::images_sent(prompt, arg_values, &self.types_by_id));
        let completion_tokens = prompt
            .max_tokens
            .unwrap_or(DEFAULT_COMPLETION_TOKEN_ESTIMATE);

        if !prompt.route.is_empty() {
            let saved_env = self.env.clone();
            let saved_names = self.local_names.clone();
            for (param, value) in prompt.params.iter().zip(arg_values.iter()) {
                self.env.bind(param.local_id, value.clone());
                self.local_names.insert(param.local_id, param.name.clone());
            }
            let outcome = self
                .select_prompt_route_model(
                    prompt,
                    callee_name,
                    prompt_tokens,
                    completion_tokens,
                    span,
                )
                .await;
            self.env = saved_env;
            self.local_names = saved_names;
            return outcome;
        }

        let required_capability = prompt.capability_required.as_deref();
        let required_output_format = prompt.output_format_required.as_deref();
        if required_capability.is_none() && required_output_format.is_none() {
            return Ok(None);
        }
        // The selection and its record are the runtime's, which native
        // code calls too.
        self.runtime
            .select_cheapest_model_recorded(callee_name, required_capability, required_output_format, prompt_tokens, completion_tokens)
            .map(Some)
            .map_err(|err| InterpError::new(InterpErrorKind::Runtime(err), span))
    }

    pub(super) fn prompt_call_cost(
        &self,
        prompt: &IrPrompt,
        model_name: &str,
        rendered: &str,
        usage: TokenUsage,
        reply_bytes: u64,
        from_cache: bool,
        span: Span,
    ) -> Result<super::super::Decimal, InterpError> {
        // No model was asked, so neither the model's price nor the cost the
        // prompt declares is spent, as in native code.
        if from_cache {
            return Ok(super::super::Decimal::ZERO);
        }
        // Tokens a provider did not report are bounded by bytes, as the
        // contract's cost bound counts them, by the runtime's one rule
        // (`bounded_usage`), which a stream's record uses too: a budget is
        // never charged less than the call cost.
        let (priced, _) = corvid_runtime::runtime::bounded_usage(usage, rendered.len() as u64, reply_bytes);
        let cost = self
            .runtime
            .model_call_cost_for(model_name, priced, prompt.batch)
            .map_err(|error| InterpError::new(InterpErrorKind::Runtime(error), span))?;
        if cost > super::super::Decimal::ZERO {
            Ok(cost)
        } else {
            Ok(prompt.effect_cost)
        }
    }

    /// Judged output guard (slice 50l): when the prompt declares
    /// `with judged "criteria" min S`, an LLM judge scores every
    /// decoded output; a below-threshold score fails the attempt as
    /// a MARSHAL error — the same class `with repair N` retries on,
    /// so guarded outputs heal until they pass the judge. Never a
    /// silent pass: judge transport failures error too.
    async fn apply_judged_guard(
        &self,
        prompt: &'ir IrPrompt,
        callee_name: &str,
        result: PromptCallResult,
        span: Span,
    ) -> Result<PromptCallResult, InterpError> {
        let Some((criteria, min)) = &prompt.judged_guard else {
            return Ok(result);
        };
        let rendered_value = match &result.value {
            Value::String(s) => s.to_string(),
            other => self.model_json(other, &prompt.return_ty, span)?.to_string(),
        };
        // The judge runs on the default model, a call like any other.
        self.require_price_under_budget("", true, span)?;
        let score = super::judge_score(self.runtime, criteria, &rendered_value)
            .await
            .map_err(|e| {
                InterpError::new(
                    InterpErrorKind::Other(corvid_runtime::judged_guard::judged_guard_could_not_run(callee_name, &e)),
                    span,
                )
            })?;
        if score < *min {
            return Err(InterpError::new(
                InterpErrorKind::UnusableReply(corvid_runtime::judged_guard::judged_guard_failure(callee_name, score, *min, criteria)),
                span,
            ));
        }
        Ok(result)
    }

    pub(super) fn decode_prompt_response(
        &self,
        prompt: &'ir IrPrompt,
        callee_name: &str,
        arg_values: &[Value],
        rendered: &str,
        actual_model: &str,
        // The model the answer is charged at: `actual_model`, or the one
        // its failed call moved to (`LlmResponse::charged_model`).
        charged_model: &str,
        response_value: serde_json::Value,
        usage: TokenUsage,
        from_cache: bool,
        response_confidence: Option<f64>,
        calibration_actual: Option<bool>,
        span: Span,
    ) -> Result<PromptCallResult, InterpError> {
        let reply_bytes = reply_text_bytes(&response_value);
        let answer_ty = super::answer_type(&prompt.return_ty);
        let declared_result_ty = &answer_ty;
        let response_value = super::answer_json(&prompt.return_ty, response_value)
            .map_err(|e| InterpError::new(InterpErrorKind::UnusableReply(refused_by_its_type(callee_name, &e.to_string())), span))?;
        let result_ty = match declared_result_ty {
            Type::Grounded(inner) => inner.as_ref(),
            other => other,
        };

        // Grounded items in the answer, as `List<Grounded<String>>`, are read
        // in the answer's plain shape and grounded below (provenance through
        // collections P3).
        let grounded_items = super::super::grounding::holds_grounded_below_top(declared_result_ty);
        let plain_result = grounded_items.then(|| super::super::grounding::plain_shape(result_ty));
        let value = super::from_model_json(response_value, plain_result.as_ref().unwrap_or(result_ty), &self.types_by_id).map_err(|e| {
            InterpError::new(
                InterpErrorKind::UnusableReply(refused_by_its_type(callee_name, &e.to_string())),
                span,
            )
        })?;

        // Every grounded value the arguments hold, at any depth, gives the
        // answer its sources (provenance through collections P2).
        let mut merged_chain = crate::ProvenanceChain::new();
        let mut has_grounded_input = false;
        for arg in arg_values {
            has_grounded_input |= merge_held_provenance(arg, &mut merged_chain);
        }
        // An answer typed `Grounded` with nothing to ground it, as when a
        // list of grounded notes is empty, is refused by name: never a
        // `Grounded` value with no sources.
        if (matches!(declared_result_ty, Type::Grounded(_)) || grounded_items) && !has_grounded_input && !prompt.produces_grounded {
            return Err(InterpError::new(
                InterpErrorKind::Other(format!(
                    "the prompt `{callee_name}` has no grounded input to cite: its arguments hold no grounded value, so its answer would have no sources"
                )),
                span,
            ));
        }

        if let Some(param_idx) = prompt.cites_strictly_param {
            if let Some(ctx_value) = arg_values.get(param_idx) {
                let response_text = self.citation_text(&value, result_ty, span)?;
                // One grounded value, or a collection of them (provenance
                // through collections P2), is cited when the answer quotes
                // text one of them holds.
                let mut held = Vec::new();
                collect_grounded_texts(ctx_value, &mut held);
                let cited = held.iter().any(|text| corvid_runtime::citation::citation_verified(text, &response_text));
                if !cited {
                    // An outage, so `try ... else` answers it and `try ...
                    // retry` asks the model again.
                    return Err(InterpError::new(
                        InterpErrorKind::Runtime(corvid_runtime::RuntimeError::AnswerNotCited { prompt: callee_name.to_string() }),
                        span,
                    ));
                }
            }
        }

        let value = if grounded_items && !matches!(declared_result_ty, Type::Grounded(_)) {
            // Each grounded item carries the prompt's sources; the answer
            // around them is the plain shape its type says.
            merged_chain.add_prompt_transform(callee_name, corvid_runtime::now_ms());
            super::super::grounding::ground_at(value, result_ty, &merged_chain, &self.types_by_id)
        } else if has_grounded_input {
            merged_chain.add_prompt_transform(callee_name, corvid_runtime::now_ms());
            let value = if grounded_items { super::super::grounding::ground_at(value, result_ty, &merged_chain, &self.types_by_id) } else { value };
            Value::Grounded(crate::value::GroundedValue::with_confidence(
                value,
                merged_chain,
                super::super::effect_compose::composed_confidence(arg_values),
            ))
        } else {
            value
        };
        let value = response_confidence
            .map(|confidence| {
                let combined = confidence.min(value_confidence(&value));
                super::super::effect_compose::with_value_confidence(value.clone(), combined)
            })
            .unwrap_or(value);

        let confidence = super::super::effect_compose::prompt_effective_confidence(prompt, &value);
        if prompt.calibrated {
            if let Some(actual_correct) = calibration_actual {
                self.runtime.record_calibration(
                    callee_name,
                    actual_model,
                    confidence,
                    actual_correct,
                );
            }
        }
        let tokens = if usage.completion_tokens > 0 {
            usage.completion_tokens as u64
        } else if usage.total_tokens > 0 {
            usage.total_tokens as u64
        } else {
            super::super::effect_compose::estimate_tokens(&self.model_json(&value, &answer_ty, span)?.to_string())
        };
        let cost = self.prompt_call_cost(prompt, charged_model, rendered, usage, reply_bytes, from_cache, span)?;

        Ok(PromptCallResult {
            value,
            cost,
            confidence,
            tokens,
            cost_charged: false,
        })
    }

    pub(super) async fn execute_prompt_call(
        &mut self,
        prompt: &'ir IrPrompt,
        callee_name: &str,
        arg_values: &[Value],
        rendered: &str,
        selected_model: Option<String>,
        span: Span,
    ) -> Result<PromptCallResult, InterpError> {
        let json_args = self.model_args(prompt, arg_values, span)?;

        if self.should_yield_boundary() {
            let action = self
                .maybe_yield(StepEvent::BeforePromptCall {
                    prompt_name: callee_name.to_string(),
                    rendered: rendered.to_string(),
                    model: selected_model.clone(),
                    input_confidence: super::super::effect_compose::composed_confidence(arg_values),
                    span,
                    env: self.env_snapshot(),
                })
                .await?;
            if let StepAction::Override(val) = action {
                let value = self.whole_answer_value(&prompt.return_ty, val).map_err(|e| {
                    InterpError::new(
                        InterpErrorKind::Marshal(format!("prompt `{callee_name}` override: {e}")),
                        span,
                    )
                })?;
                let confidence =
                    super::super::effect_compose::prompt_effective_confidence(prompt, &value);
                let tokens = super::super::effect_compose::estimate_tokens(
                    &self.answer_model_json(&value, &prompt.return_ty, span)?.to_string(),
                );
                let model_name = selected_model
                    .clone()
                    .unwrap_or_else(|| self.runtime.default_model().to_string());
                let cost = self.prompt_call_cost(
                    prompt,
                    &model_name,
                    rendered,
                    TokenUsage {
                        prompt_tokens: super::super::effect_compose::estimate_tokens(rendered)
                            as u32,
                        completion_tokens: tokens as u32,
                        total_tokens: (super::super::effect_compose::estimate_tokens(rendered)
                            + tokens) as u32,
                        cache_read_tokens: 0,
                        cache_write_tokens: 0,
                    },
                    0,
                    false,
                    span,
                )?;
                return Ok(PromptCallResult {
                    value,
                    cost,
                    confidence,
                    tokens,
                    cost_charged: false,
                });
            }
        }

        let output_schema = crate::schema::prompt_output_schema(&prompt.return_ty, &self.types_by_id);
        let sampling = self.resolve_sampling(prompt, selected_model.as_deref().unwrap_or(""));
        // Conversation history + context-window policy (46c): build
        // the segmented message form, then drop history OLDEST-FIRST
        // until the request fits the selected model's declared
        // window (minus the completion reserve). Deterministic —
        // replay reproduces the same truncation.
        let mut segments =
            super::build_message_segments(prompt, arg_values, rendered, &self.types_by_id, span)?;
        let mut final_rendered = rendered.to_string();
        if !segments.is_empty() {
            // A call that names no model is answered by the default
            // model, whose declared window then applies.
            let answering = self.runtime.answering_model(selected_model.as_deref().unwrap_or(""));
            let window = self
                .ir
                .models
                .iter()
                .find(|m| m.name == answering)
                .and_then(|m| m.context_window);
            let reserve = sampling.max_tokens.unwrap_or(super::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
            segments
                .fit_to_window(callee_name, window, reserve)
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;
            final_rendered = segments.concat();
        }
        // The messages the first request sends, which a retry of a prompt
        // with an image sends again.
        let first_messages = segments.flatten();
        let req = LlmRequest {
            output_type: corvid_prompt_format::prompt_reply_type_name(&prompt.return_ty, &self.types_by_id),
            cache_point: super::cache_point_for(prompt),
            declared_in: prompt.declared_in.clone(),
            prompt: callee_name.to_string(),
            model: selected_model.clone().unwrap_or_default(),
            rendered: final_rendered,
            args: json_args,
            output_schema,
            sampling,
            messages: first_messages.clone(),
        };
        let actual_model = if req.model.is_empty() {
            self.runtime.default_model().to_string()
        } else {
            req.model.clone()
        };
        self.require_price_under_budget(&actual_model, !prompt.batch, span)?;
        // A cancelled run, or arm, makes no further model call (cancel a run
        // CR-1). A model call undoes nothing, so it never crosses a gate.
        if self.arm_gate.as_ref().is_some_and(|gate| gate.is_cancelled()) {
            return Err(self.gate_stop(span));
        }
        let start = std::time::Instant::now();
        // A function-calling prompt keeps its conversation: a retry is one
        // more turn of it, with its functions and their results.
        let mut conversation = None;
        let resp = if prompt.params.iter().any(|p| matches!(p.ty, Type::Function { .. })) {
            let (resp, kept) = self.call_with_functions(prompt, arg_values, &req, &actual_model, prompt.batch, span).await?;
            conversation = Some(kept);
            resp
        } else if prompt.batch {
            // `with batch` (batch requests BR-3): the provider's batch API,
            // from a durable job, which waits for the answer.
            self.runtime.call_llm_batch(req).await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?
        } else {
            self.runtime.call_llm_cacheable(req, prompt.cacheable).await
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?
        };
        let elapsed_ms = start.elapsed().as_millis() as u64;

        if self.should_yield_boundary() {
            let action = self
                .maybe_yield(StepEvent::AfterPromptCall {
                    prompt_name: callee_name.to_string(),
                    result: resp.value.clone(),
                    result_confidence: prompt.effect_confidence.min(
                        super::super::effect_compose::composed_confidence(arg_values),
                    ),
                    elapsed_ms,
                    span,
                })
                .await?;
            if let StepAction::Override(val) = action {
                let value = self.whole_answer_value(&prompt.return_ty, val).map_err(|e| {
                    InterpError::new(
                        InterpErrorKind::Marshal(format!("prompt `{callee_name}` override: {e}")),
                        span,
                    )
                })?;
                let confidence =
                    super::super::effect_compose::prompt_effective_confidence(prompt, &value);
                let tokens = super::super::effect_compose::estimate_tokens(
                    &self.answer_model_json(&value, &prompt.return_ty, span)?.to_string(),
                );
                let cost = self.prompt_call_cost(
                    prompt,
                    &actual_model,
                    rendered,
                    TokenUsage {
                        prompt_tokens: super::super::effect_compose::estimate_tokens(rendered)
                            as u32,
                        completion_tokens: tokens as u32,
                        total_tokens: (super::super::effect_compose::estimate_tokens(rendered)
                            + tokens) as u32,
                        cache_read_tokens: 0,
                        cache_write_tokens: 0,
                    },
                    0,
                    false,
                    span,
                )?;
                return Ok(PromptCallResult {
                    value,
                    cost,
                    confidence,
                    tokens,
                    cost_charged: false,
                });
            }
        }

        let first = match self.decode_prompt_response(
            prompt,
            callee_name,
            arg_values,
            rendered,
            &actual_model,
            resp.charged_model(&actual_model),
            resp.value.clone(),
            resp.usage,
            resp.from_cache,
            resp.confidence,
            resp.calibration.map(|c| c.actual_correct),
            span,
        ) {
            Ok(result) => self
                .apply_judged_guard(prompt, callee_name, result, span)
                .await
                .map_err(|e| (e, RefusedBy::Judge)),
            Err(e) => Err((e, RefusedBy::Type)),
        };

        // Structured-output auto-repair (slice 46h): on an unusable
        // reply, re-ask saying what refused it (its type, or the judge)
        // and why — bounded by `with repair N`. Every attempt is a
        // fully traced LLM call (replay reproduces the sequence),
        // and failed attempts still cost: their estimated cost
        // accumulates onto the final result.
        let (mut last_err, mut refused_by, mut wasted_cost) = match first {
            Ok(result) => return Ok(result),
            Err((e, refused_by)) if matches!(e.kind, InterpErrorKind::UnusableReply(_)) => {
                let wasted = self.prompt_call_cost(prompt, resp.charged_model(&actual_model), rendered, resp.usage, reply_text_bytes(&resp.value), resp.from_cache, span)?;
                (e, refused_by, wasted)
            }
            Err((e, _)) => return Err(e),
        };
        let attempts = prompt.repair_attempts.unwrap_or(0);
        // Where the refused reply was read from, when it is a line of the
        // project's recorded answers and not a model's reply.
        let mut recorded_from = resp.recorded_from;
        let mut failed_value = resp.value;
        for _ in 0..attempts {
            let InterpErrorKind::UnusableReply(feedback) = &last_err.kind else {
                return Err(last_err);
            };
            let retry_rendered = corvid_runtime::prompt_repair_rendered(rendered, &failed_value, refused_by, feedback);
            let retry_resp = if let Some(conversation) = conversation.as_mut() {
                // The refused answer and what refused it are the
                // conversation's next turns (readiness item 433).
                let feedback = feedback.clone();
                self.retry_with_functions(prompt, arg_values, conversation, &failed_value, refused_by, &feedback, span).await?
            } else {
                let retry_req = LlmRequest {
                    output_type: corvid_prompt_format::prompt_reply_type_name(&prompt.return_ty, &self.types_by_id),
                    cache_point: super::cache_point_for(prompt),
                    declared_in: prompt.declared_in.clone(),
                    prompt: callee_name.to_string(),
                    model: actual_model.clone(),
                    rendered: retry_rendered.clone(),
                    args: self.model_args(prompt, arg_values, span)?,
                    output_schema: crate::schema::prompt_output_schema(&prompt.return_ty, &self.types_by_id),
                    // The first request's own, as native code retries: a
                    // retry carries no other limit or temperature than the
                    // request it repeats.
                    sampling,
                    // A prompt with an image keeps it on its retry, by the
                    // rule native code retries by.
                    messages: corvid_runtime::conversation::retry_messages(&first_messages, rendered, &retry_rendered),
                };
                // A batch prompt's retry is a batch too, at the batch price.
                if prompt.batch {
                    self.runtime.call_llm_batch(retry_req).await
                } else {
                    self.runtime.call_llm_cacheable(retry_req, false).await
                }
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?
            };
            match match self.decode_prompt_response(
                prompt,
                callee_name,
                arg_values,
                &retry_rendered,
                &actual_model,
                retry_resp.charged_model(&actual_model),
                retry_resp.value.clone(),
                retry_resp.usage,
                retry_resp.from_cache,
                retry_resp.confidence,
                retry_resp.calibration.map(|c| c.actual_correct),
                span,
            ) {
                Ok(result) => self
                    .apply_judged_guard(prompt, callee_name, result, span)
                    .await
                    .map_err(|e| (e, RefusedBy::Judge)),
                Err(e) => Err((e, RefusedBy::Type)),
            } {
                Ok(mut result) => {
                    result.cost = super::super::add_spend(result.cost, wasted_cost, span)?;
                    return Ok(result);
                }
                Err((e, kind)) if matches!(e.kind, InterpErrorKind::UnusableReply(_)) => {
                    let wasted = self.prompt_call_cost(prompt, retry_resp.charged_model(&actual_model), &retry_rendered, retry_resp.usage, reply_text_bytes(&retry_resp.value), retry_resp.from_cache, span)?;
                    wasted_cost = super::super::add_spend(wasted_cost, wasted, span)?;
                    failed_value = retry_resp.value;
                    recorded_from = retry_resp.recorded_from;
                    last_err = e;
                    refused_by = kind;
                }
                Err((e, _)) => return Err(e),
            }
        }
        // Told only now: a retry is told the type's own reason, in the
        // words native code tells it in.
        Err(match refused_by {
            RefusedBy::Type => naming_the_recorded_answer(last_err, callee_name, recorded_from.as_ref()),
            RefusedBy::Judge => last_err,
        })
    }
}

/// What a reply of prompt `callee_name` is told when its type refuses it
/// for `reason`.
fn refused_by_its_type(callee_name: &str, reason: &str) -> String {
    format!("prompt `{callee_name}`: {reason}")
}

/// `refused`, the stop for a reply its prompt's type refused, naming the
/// line to correct when the reply was read from the project's recorded
/// answers (`recorded_from`). Such a reply is a mistake in the project's
/// own file, so the stop says which line, and a `try ... else` that
/// answers in its place says so too (`InterpError::said_by_fallback`). A
/// model's reply is the model's mistake: its stop is `refused` as it was,
/// and a fallback answers it without a word.
pub(super) fn naming_the_recorded_answer(
    mut refused: InterpError,
    callee_name: &str,
    recorded_from: Option<&corvid_runtime::llm::recorded::RecordedSource>,
) -> InterpError {
    let (Some(source), InterpErrorKind::UnusableReply(told)) = (recorded_from, &refused.kind) else {
        return refused;
    };
    let reason = told.strip_prefix(&refused_by_its_type(callee_name, "")).unwrap_or(told);
    let said = source.refused(callee_name, reason);
    refused.kind = InterpErrorKind::UnusableReply(said.clone());
    refused.said_by_fallback = Some(said);
    refused
}

/// Merge into `chain` the provenance of every grounded value `value`
/// holds: itself, or inside a list, an option, a result, a record, a sum
/// type's fields or a map's values (provenance through collections P2).
/// Whether it held any.
pub(super) fn merge_held_provenance(value: &Value, chain: &mut crate::ProvenanceChain) -> bool {
    match value {
        Value::Grounded(grounded) => {
            chain.merge(&grounded.provenance);
            merge_held_provenance(&grounded.inner.get(), chain);
            true
        }
        Value::List(list) => list.iter_cloned().iter().fold(false, |held, item| merge_held_provenance(item, chain) | held),
        Value::OptionSome(inner) | Value::ResultOk(inner) | Value::ResultErr(inner) => merge_held_provenance(&inner.get(), chain),
        Value::Struct(record) => record.with_fields(|fields| fields.values().fold(false, |held, field| merge_held_provenance(field, chain) | held)),
        Value::Enum(sum) => sum.fields_cloned().iter().fold(false, |held, field| merge_held_provenance(field, chain) | held),
        Value::Map(map) => map.values_cloned().iter().fold(false, |held, item| merge_held_provenance(item, chain) | held),
        _ => false,
    }
}

/// The texts an answer may quote to cite a grounded value `value` holds,
/// alone or in a collection: each string a grounded value holds, at any
/// depth, as a search result's row holds its passage and its source; a
/// grounded value holding no string, such as a number, as its display
/// text. Each is checked on its own, so an answer quoting a passage cites
/// it, whatever the record's field names or punctuation.
fn collect_grounded_texts(value: &Value, texts: &mut Vec<String>) {
    match value {
        Value::Grounded(grounded) => {
            let inner = grounded.inner.get();
            let before = texts.len();
            collect_strings(&inner, texts);
            if texts.len() == before {
                texts.push(format!("{inner}"));
            }
        }
        Value::List(list) => list.iter_cloned().iter().for_each(|item| collect_grounded_texts(item, texts)),
        Value::OptionSome(inner) | Value::ResultOk(inner) | Value::ResultErr(inner) => collect_grounded_texts(&inner.get(), texts),
        Value::Struct(record) => record.with_fields(|fields| fields.values().for_each(|field| collect_grounded_texts(field, texts))),
        Value::Enum(sum) => sum.fields_cloned().iter().for_each(|field| collect_grounded_texts(field, texts)),
        Value::Map(map) => map.values_cloned().iter().for_each(|item| collect_grounded_texts(item, texts)),
        _ => {}
    }
}

/// Every string `value` holds, at any depth.
fn collect_strings(value: &Value, texts: &mut Vec<String>) {
    match value {
        Value::String(text) => texts.push(text.to_string()),
        Value::Grounded(grounded) => collect_strings(&grounded.inner.get(), texts),
        Value::List(list) => list.iter_cloned().iter().for_each(|item| collect_strings(item, texts)),
        Value::OptionSome(inner) | Value::ResultOk(inner) | Value::ResultErr(inner) => collect_strings(&inner.get(), texts),
        Value::Struct(record) => record.with_fields(|fields| fields.values().for_each(|field| collect_strings(field, texts))),
        Value::Enum(sum) => sum.fields_cloned().iter().for_each(|field| collect_strings(field, texts)),
        Value::Map(map) => map.values_cloned().iter().for_each(|item| collect_strings(item, texts)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::collect_grounded_texts;
    use crate::value::{GroundedValue, ListValue, StructValue, Value};

    fn grounded(value: Value) -> Value {
        Value::Grounded(GroundedValue::new(value, crate::ProvenanceChain::with_retrieval("Chunk[\"a\"]", 1)))
    }

    /// A grounded record is cited by quoting the text it holds, so each of
    /// its strings is a citable text of its own, not the record's debug or
    /// JSON form, which no answer quotes.
    #[test]
    fn a_grounded_record_is_cited_by_the_text_it_holds() {
        let row = Value::Struct(StructValue::new(
            corvid_resolve::DefId(1),
            "Chunk",
            vec![("id".to_string(), Value::String("a".into())), ("text".to_string(), Value::String("the river runs north to the sea".into()))],
        ));
        let mut texts = Vec::new();
        collect_grounded_texts(&Value::List(ListValue::new(vec![grounded(row.clone())])), &mut texts);
        assert!(texts.contains(&"the river runs north to the sea".to_string()), "{texts:?}");
        assert!(texts.iter().any(|text| corvid_runtime::citation::citation_verified(text, "It says the river runs north to the sea.")));

        let mut alone = Vec::new();
        collect_grounded_texts(&grounded(row), &mut alone);
        assert_eq!(alone, texts, "one grounded value is cited as a collection's items are");

        let mut number = Vec::new();
        collect_grounded_texts(&grounded(Value::Int(42)), &mut number);
        assert_eq!(number, vec!["42".to_string()], "a value holding no text is cited by its display");

        let mut plain = Vec::new();
        collect_grounded_texts(&Value::String("not retrieved".into()), &mut plain);
        assert!(plain.is_empty(), "nothing ungrounded is citable");
    }
}

/// The bytes of a model's reply as it sent it: its text, or the JSON text
/// of a structured reply. A bound on its tokens when none are reported.
/// The bytes of a model's reply, by the runtime's one rule.
pub(super) fn reply_text_bytes(reply: &serde_json::Value) -> u64 {
    corvid_runtime::runtime::reply_text_bytes(reply)
}
