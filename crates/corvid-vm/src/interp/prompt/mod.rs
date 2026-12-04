use super::{ExprFlow, Interpreter};

mod adversarial;
mod cost;
mod journal;
mod model_json;
mod tools;
mod route_dispatch;
mod voting;
use crate::errors::{InterpError, InterpErrorKind};
use crate::value::{StreamChunk, StreamResumeContext, Value};
use crate::value_to_json;
use async_recursion::async_recursion;
use corvid_ast::Span;
use corvid_ir::IrPrompt;
use corvid_runtime::{trace_text, TraceEvent};
use corvid_types::Type;
pub(crate) use model_json::{from_model_json, to_model_json, to_model_text};

/// The program's declared types, by id, as the prompt renderers need them.
pub(crate) type TypesById<'a> = std::collections::HashMap<corvid_resolve::DefId, &'a corvid_ir::IrType>;

pub(super) use corvid_runtime::DEFAULT_COMPLETION_TOKEN_ESTIMATE;

struct PromptCallResult {
    value: Value,
    /// Exact (exact money EM-1).
    cost: super::Decimal,
    confidence: f64,
    tokens: u64,
    cost_charged: bool,
}

impl<'ir> Interpreter<'ir> {
    /// The prompt's rendered text, with each argument in its JSON form.
    pub(super) fn render_prompt_text(&self, prompt: &IrPrompt, args: &[Value], span: Span) -> Result<String, InterpError> {
        render_prompt(prompt, args, &self.types_by_id)
            .map_err(|message| InterpError::new(InterpErrorKind::Marshal(message), span))
    }

    /// Each argument as the model is shown it, for the request and its
    /// trace.
    pub(super) fn model_args(&self, prompt: &IrPrompt, args: &[Value], span: Span) -> Result<Vec<serde_json::Value>, InterpError> {
        prompt
            .params
            .iter()
            .zip(args)
            .map(|(param, value)| {
                // An image travels as an attachment and a function as a
                // tool definition, not as argument data; the recorded
                // argument keeps the placeholder the trace has always shown.
                if is_prompt_image(value) || matches!(param.ty, Type::Function { .. }) {
                    return Ok(value_to_json(value));
                }
                to_model_json(value, &param.ty, &self.types_by_id).map_err(|e| {
                    InterpError::new(InterpErrorKind::Marshal(format!("prompt argument `{}`: {e}", param.name)), span)
                })
            })
            .collect()
    }

    /// The text a citation check compares: a `String`'s own words, and any
    /// other value's JSON form. Quoting a string would make a short
    /// context fail to match a longer reply that contains it; native code
    /// compares the same texts.
    pub(super) fn citation_text(&self, value: &Value, ty: &Type, span: Span) -> Result<String, InterpError> {
        let value = match value {
            Value::Grounded(grounded) => grounded.inner.get(),
            other => other.clone(),
        };
        match value {
            Value::String(text) => Ok(text.to_string()),
            other => Ok(self.model_json(&other, ty, span)?.to_string()),
        }
    }

    /// A value of type `ty` as a model is shown it.
    pub(super) fn model_json(&self, value: &Value, ty: &Type, span: Span) -> Result<serde_json::Value, InterpError> {
        let ty = match ty {
            Type::Stream(inner) => inner.as_ref(),
            other => other,
        };
        to_model_json(value, ty, &self.types_by_id)
            .map_err(|e| InterpError::new(InterpErrorKind::Marshal(e), span))
    }

    /// A typed stream's answer as the stream it is (typed prompt streams
    /// TS-2): one chunk per item, in order. The call's cost and tokens ride
    /// the last item, as a streamed answer's ride its final chunk. A
    /// grounded answer grounds each item with its sources.
    fn stream_items(result: PromptCallResult) -> Vec<StreamChunk> {
        let (items, grounding) = match result.value {
            Value::Grounded(grounded) => match grounded.inner.get() {
                Value::List(list) => (list.iter_cloned(), Some((grounded.provenance.clone(), grounded.confidence))),
                other => (vec![other], Some((grounded.provenance.clone(), grounded.confidence))),
            },
            Value::List(list) => (list.iter_cloned(), None),
            other => (vec![other], None),
        };
        let last = items.len().saturating_sub(1);
        items
            .into_iter()
            .enumerate()
            .map(|(index, item)| {
                let item = match &grounding {
                    Some((provenance, confidence)) => Value::Grounded(crate::value::GroundedValue::with_confidence(item, provenance.clone(), *confidence)),
                    None => item,
                };
                let (cost, tokens) = if index == last { (result.cost, result.tokens) } else { (corvid_decimal::Decimal::ZERO, 0) };
                StreamChunk::with_metrics(item, cost, result.confidence, tokens)
            })
            .collect()
    }

    async fn finalize_prompt_result(
        &self,
        prompt: &'ir IrPrompt,
        callee_name: &str,
        arg_values: &[Value],
        result: PromptCallResult,
        span: Span,
    ) -> Result<ExprFlow, InterpError> {
        if corvid_prompt_format::streamed_item(&prompt.return_ty).is_some() {
            let tokens = result.tokens;
            let confidence = result.confidence;
            let backpressure = super::effect_compose::prompt_backpressure(prompt);
            let early = |error: InterpErrorKind| InterpError::new(error, span);
            let refused = match (prompt.max_tokens, prompt.min_confidence) {
                (Some(limit), _) if tokens > limit => Some(early(InterpErrorKind::TokenLimitExceeded { limit, used: tokens })),
                (_, Some(floor)) if confidence < floor => Some(early(InterpErrorKind::ConfidenceFloorBreached { floor, actual: confidence })),
                _ => None,
            };
            if let Some(error) = refused {
                return self.singleton_stream_error(error, backpressure).await.map(ExprFlow::Value);
            }
            let chunks = Self::stream_items(result);
            let (sender, stream) = crate::value::StreamValue::channel(backpressure);
            stream.spawn_producer(async move {
                for chunk in chunks {
                    if !sender.send_chunk(Ok(chunk)).await {
                        return;
                    }
                }
            });
            stream.set_resume_context(StreamResumeContext {
                prompt_name: callee_name.to_string(),
                args: arg_values.to_vec(),
                provider_session: None,
            });
            return Ok(ExprFlow::Value(Value::Stream(stream)));
        }
        if matches!(&prompt.return_ty, Type::Stream(_)) {
            let chunk = StreamChunk::with_metrics(
                result.value,
                result.cost,
                result.confidence,
                result.tokens,
            );
            if let Some(limit) = prompt.max_tokens {
                if chunk.tokens > limit {
                    return self
                        .singleton_stream_error(
                            InterpError::new(
                                InterpErrorKind::TokenLimitExceeded {
                                    limit,
                                    used: chunk.tokens,
                                },
                                span,
                            ),
                            super::effect_compose::prompt_backpressure(prompt),
                        )
                        .await
                        .map(ExprFlow::Value);
                }
            }
            if let Some(floor) = prompt.min_confidence {
                if chunk.confidence < floor {
                    return self
                        .singleton_stream_error(
                            InterpError::new(
                                InterpErrorKind::ConfidenceFloorBreached {
                                    floor,
                                    actual: chunk.confidence,
                                },
                                span,
                            ),
                            super::effect_compose::prompt_backpressure(prompt),
                        )
                        .await
                        .map(ExprFlow::Value);
                }
            }
            let value = self
                .singleton_stream(chunk, super::effect_compose::prompt_backpressure(prompt))
                .await?;
            if let Value::Stream(stream) = &value {
                stream.set_resume_context(StreamResumeContext {
                    prompt_name: callee_name.to_string(),
                    args: arg_values.to_vec(),
                    provider_session: None,
                });
            }
            Ok(ExprFlow::Value(value))
        } else {
            // Provenance Propagation slice 7b: wrap in `Value::Grounded`
            // when the prompt's effect row carries `data: grounded`,
            // mirroring the typechecker's Design X return-type
            // promotion. Without this the IR's `UnwrapGrounded` (which
            // the typechecker inserts at every implicit
            // `Grounded<T> -> T` coercion site) finds a plain value at
            // runtime and panics. Grounding happens BEFORE confidence
            // composition so the confidence rides on the Grounded
            // wrapper, not buried inside.
            let grounded = super::grounding::maybe_ground_prompt_result(
                prompt,
                callee_name,
                result.value,
            );
            Ok(ExprFlow::Value(
                super::effect_compose::with_value_confidence(grounded, result.confidence),
            ))
        }
    }

    async fn maybe_escalate_stream_result(
        &mut self,
        prompt: &'ir IrPrompt,
        callee_name: &str,
        arg_values: &[Value],
        result: PromptCallResult,
        span: Span,
    ) -> Result<PromptCallResult, InterpError> {
        if !matches!(&prompt.return_ty, Type::Stream(_)) {
            return Ok(result);
        }
        let Some(threshold) = prompt.min_confidence else {
            return Ok(result);
        };
        if result.confidence >= threshold {
            return Ok(result);
        }
        let Some(escalate_to) = prompt.escalate_to.as_deref() else {
            return Ok(result);
        };

        let rendered = self.render_prompt_text(prompt, arg_values, span)?;
        let partial = self.model_json(&result.value, &prompt.return_ty, span)?;
        let continuation_rendered = format!(
            "{rendered}\n\nContinue from partial output:\n{}",
            trace_text(&partial)
        );
        let prompt_tokens = super::effect_compose::estimate_tokens(&continuation_rendered);
        let completion_tokens = prompt
            .max_tokens
            .unwrap_or(DEFAULT_COMPLETION_TOKEN_ESTIMATE);
        let selected_model = self.select_named_prompt_model(
            callee_name,
            escalate_to,
            prompt.output_format_required.as_deref(),
            prompt_tokens,
            completion_tokens,
            None,
            None,
            span,
        )?;
        self.runtime.tracer().emit(TraceEvent::StreamUpgrade {
            ts_ms: corvid_runtime::now_ms(),
            run_id: self.runtime.tracer().run_id().to_string(),
            prompt: callee_name.to_string(),
            to_model: selected_model.clone(),
            confidence_observed: result.confidence,
            threshold,
            partial: partial.clone(),
        });
        let mut upgraded = self
            .execute_prompt_call(
                prompt,
                callee_name,
                arg_values,
                &continuation_rendered,
                Some(selected_model),
                span,
            )
            .await?;
        upgraded.cost = super::add_spend(upgraded.cost, result.cost, span)?;
        upgraded.tokens += result.tokens;
        Ok(upgraded)
    }

    #[async_recursion]
    async fn dispatch_prompt(
        &mut self,
        prompt: &'ir IrPrompt,
        callee_name: &str,
        arg_values: &[Value],
        span: Span,
    ) -> Result<PromptCallResult, InterpError> {
        let rendered = self.render_prompt_text(prompt, arg_values, span)?;
        if prompt.ensemble.is_some() {
            self.dispatch_ensemble_prompt(prompt, callee_name, arg_values, rendered.clone(), span)
                .await
        } else if prompt.adversarial.is_some() {
            self.dispatch_adversarial_prompt(
                prompt,
                callee_name,
                arg_values,
                rendered.clone(),
                span,
            )
            .await
        } else if let Some(spec) = &prompt.rollout {
            let prompt_tokens = super::effect_compose::estimate_tokens(&rendered);
            let completion_tokens = prompt
                .max_tokens
                .unwrap_or(DEFAULT_COMPLETION_TOKEN_ESTIMATE);
            let chosen_model = if self
                .runtime
                .choose_rollout_variant(spec.variant_percent)
                .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?
            {
                spec.variant_name.clone()
            } else {
                spec.baseline_name.clone()
            };
            self.runtime.tracer().emit(TraceEvent::AbVariantChosen {
                ts_ms: corvid_runtime::now_ms(),
                run_id: self.runtime.tracer().run_id().to_string(),
                prompt: callee_name.to_string(),
                variant: spec.variant_name.clone(),
                baseline: spec.baseline_name.clone(),
                rollout_pct: spec.variant_percent,
                chosen: chosen_model.clone(),
            });
            let selected_model = self.select_named_prompt_model(
                callee_name,
                &chosen_model,
                prompt.output_format_required.as_deref(),
                prompt_tokens,
                completion_tokens,
                None,
                None,
                span,
            )?;
            self.execute_prompt_call(
                prompt,
                callee_name,
                arg_values,
                &rendered,
                Some(selected_model),
                span,
            )
            .await
        } else if !prompt.progressive.is_empty() {
            let prompt_tokens = super::effect_compose::estimate_tokens(&rendered);
            let completion_tokens = prompt
                .max_tokens
                .unwrap_or(DEFAULT_COMPLETION_TOKEN_ESTIMATE);
            let stage_sequence: Vec<String> = prompt
                .progressive
                .iter()
                .map(|stage| stage.model_name.clone())
                .collect();
            for (stage_index, stage) in prompt.progressive.iter().enumerate() {
                let selected_model = self.select_named_prompt_model(
                    callee_name,
                    &stage.model_name,
                    prompt.output_format_required.as_deref(),
                    prompt_tokens,
                    completion_tokens,
                    None,
                    Some(stage_index),
                    span,
                )?;
                let result = self
                    .execute_prompt_call(
                        prompt,
                        callee_name,
                        arg_values,
                        &rendered,
                        Some(selected_model),
                        span,
                    )
                    .await?;
                if !matches!(&prompt.return_ty, Type::Stream(_)) {
                    self.charge_cost(result.cost, span)?;
                }
                let result = PromptCallResult {
                    cost_charged: !matches!(&prompt.return_ty, Type::Stream(_)),
                    ..result
                };
                match stage.threshold {
                    None => {
                        if stage_index > 0 {
                            self.runtime
                                .tracer()
                                .emit(TraceEvent::ProgressiveExhausted {
                                    ts_ms: corvid_runtime::now_ms(),
                                    run_id: self.runtime.tracer().run_id().to_string(),
                                    prompt: callee_name.to_string(),
                                    stages: stage_sequence.clone(),
                                });
                        }
                        return Ok(result);
                    }
                    Some(threshold) if result.confidence >= threshold => {
                        return Ok(result);
                    }
                    Some(threshold) => {
                        self.runtime
                            .tracer()
                            .emit(TraceEvent::ProgressiveEscalation {
                                ts_ms: corvid_runtime::now_ms(),
                                run_id: self.runtime.tracer().run_id().to_string(),
                                prompt: callee_name.to_string(),
                                from_stage: stage_index,
                                to_stage: stage_index + 1,
                                confidence_observed: result.confidence,
                                threshold,
                            });
                    }
                }
            }
            unreachable!("progressive prompt has at least one stage")
        } else {
            let selected_model = self
                .select_prompt_model(prompt, callee_name, &rendered, arg_values, span)
                .await?;
            self.execute_prompt_call(
                prompt,
                callee_name,
                arg_values,
                &rendered,
                selected_model,
                span,
            )
            .await
        }
    }
}

/// String extraction for AiMessage fields: strings pass through
/// verbatim; anything else renders as its JSON text.
fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.to_string(),
        other => value_to_json(other).to_string(),
    }
}

fn render_prompt(prompt: &IrPrompt, args: &[Value], types: &TypesById) -> Result<String, String> {
    // Conversation history (46c): with a history param, the
    // canonical rendered form is ALWAYS the role-labeled concat —
    // history in splice order between the declaration's system
    // blocks and the current turn. Best-effort here (a String
    // cannot error); strict role validation happens in
    // `build_message_segments` before dispatch.
    if let Some(idx) = prompt.history_param {
        let mut parts: Vec<String> = Vec::new();
        let turn: Vec<(String, String)> = if prompt.messages.is_empty() {
            vec![(
                "user".to_string(),
                render_template(&prompt.template, prompt, args, types)?,
            )]
        } else {
            prompt
                .messages
                .iter()
                .map(|m| Ok((m.role.clone(), render_template(&m.template, prompt, args, types)?)))
                .collect::<Result<_, String>>()?
        };
        for (role, content) in turn.iter().filter(|(r, _)| r == "system") {
            parts.push(format!("[{role}] {content}"));
        }
        if let Some(Value::List(list)) = args.get(idx) {
            for i in 0..list.len() {
                if let Some(Value::Struct(sv)) = list.get(i) {
                    let role = sv
                        .get_field("role")
                        .map(|v| value_text(&v))
                        .unwrap_or_default();
                    let content = sv
                        .get_field("content")
                        .map(|v| value_text(&v))
                        .unwrap_or_default();
                    parts.push(format!("[{role}] {content}"));
                }
            }
        }
        for (role, content) in turn.iter().filter(|(r, _)| r != "system") {
            parts.push(format!("[{role}] {content}"));
        }
        return Ok(parts.join("\n"));
    }
    render_template(&prompt.template, prompt, args, types)
}

/// The three segments of a prompt request (slice 46c): declaration
/// system blocks, spliced history, and the current turn. Kept
/// separate so context-window truncation can drop history
/// oldest-first without ever touching the other two.
pub(crate) struct MessageSegments {
    pub system: Vec<corvid_runtime::llm::LlmMessage>,
    pub history: Vec<corvid_runtime::llm::LlmMessage>,
    pub turn: Vec<corvid_runtime::llm::LlmMessage>,
}

impl MessageSegments {
    pub fn is_empty(&self) -> bool {
        self.system.is_empty() && self.history.is_empty() && self.turn.is_empty()
    }

    pub fn flatten(&self) -> Vec<corvid_runtime::llm::LlmMessage> {
        let mut out =
            Vec::with_capacity(self.system.len() + self.history.len() + self.turn.len());
        out.extend(self.system.iter().cloned());
        out.extend(self.history.iter().cloned());
        out.extend(self.turn.iter().cloned());
        out
    }

    pub fn concat(&self) -> String {
        self.flatten()
            .iter()
            .map(|m| format!("[{}] {}", m.role, m.content))
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Build the segmented message form. Errors with the offending
/// index when a history entry carries a role outside
/// system/user/assistant.
/// Where the provider may cache a `with provider_cache` prompt (AI breadth
/// B6b): after its system messages, or after its template's text before
/// the first placeholder. The checker refuses the declaration on a prompt
/// with neither, so a declared prompt always has one.
pub(crate) fn cache_point_for(prompt: &IrPrompt) -> Option<corvid_runtime::llm::CachePoint> {
    if !prompt.provider_cache {
        return None;
    }
    if prompt.messages.iter().any(|message| message.role == "system") {
        return Some(corvid_runtime::llm::CachePoint::AfterSystem);
    }
    // The checker's rule for whether there is a prefix to cache, read the
    // same way.
    let names: Vec<&str> = prompt.params.iter().map(|param| param.name.as_str()).collect();
    let bytes = corvid_ast::prompt_template::fixed_prefix_len(&prompt.template, &names);
    (bytes > 0).then_some(corvid_runtime::llm::CachePoint::AfterPrefix { bytes })
}

pub(crate) fn build_message_segments(
    prompt: &IrPrompt,
    args: &[Value],
    rendered: &str,
    types: &TypesById,
    span: Span,
) -> Result<MessageSegments, InterpError> {
    let render_error = |message: String| InterpError::new(InterpErrorKind::Marshal(message), span);
    use corvid_runtime::llm::LlmMessage;
    let has_roles = !prompt.messages.is_empty();
    let has_history = prompt.history_param.is_some();
    let mut images = Vec::new();
    for (param, value) in prompt.params.iter().zip(args) {
        if is_prompt_image(value) {
            let parse_error = |msg: String| InterpError::new(InterpErrorKind::Marshal(
                format!("invalid image for {}: {msg}", param.name)), span);
            let image: corvid_runtime::llm::PromptImage = serde_json::from_value(value_to_json(value))
                .map_err(|err| parse_error(err.to_string()))?;
            image.validate().map_err(parse_error)?;
            images.push(image);
        }
    }
    if !has_roles && !has_history && images.is_empty() {
        return Ok(MessageSegments {
            system: Vec::new(),
            history: Vec::new(),
            turn: Vec::new(),
        });
    }

    let mut system = Vec::new();
    let mut turn = Vec::new();
    if has_roles {
        for m in &prompt.messages {
            let msg = LlmMessage {
                images: Vec::new(),
                role: m.role.clone(),
                content: render_template(&m.template, prompt, args, types).map_err(render_error)?,
            };
            if m.role == "system" {
                system.push(msg);
            } else {
                turn.push(msg);
            }
        }
    } else {
        turn.push(LlmMessage {
            images: Vec::new(),
            role: "user".to_string(),
            content: render_template(&prompt.template, prompt, args, types).map_err(render_error)?,
        });
    }

    let mut history = Vec::new();
    if let Some(idx) = prompt.history_param {
        if let Some(Value::List(list)) = args.get(idx) {
            for i in 0..list.len() {
                let Some(Value::Struct(sv)) = list.get(i) else {
                    return Err(InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "AiMessage".into(),
                            got: "a non-struct history entry".into(),
                        },
                        span,
                    ));
                };
                let role = sv
                    .get_field("role")
                    .map(|v| value_text(&v))
                    .unwrap_or_default();
                let content = sv
                    .get_field("content")
                    .map(|v| value_text(&v))
                    .unwrap_or_default();
                if role != "system" && role != "user" && role != "assistant" {
                    return Err(InterpError::new(
                        InterpErrorKind::TypeMismatch {
                            expected: "history roles system/user/assistant".into(),
                            got: format!("`{role}` at history index {i}"),
                        },
                        span,
                    ));
                }
                history.push(LlmMessage { role, content, images: Vec::new() });
            }
        }
    }

    if !images.is_empty() {
        if let Some(user) = turn.iter_mut().rev().find(|m| m.role == "user") {
            user.images = images;
        } else {
            turn.push(LlmMessage { role: "user".into(), content: String::new(), images });
        }
    }

    // The escalation path appends continuation text to `rendered`;
    // the canonical-prefix rule turns the suffix into a final user
    // message (46b) — applies to the history form too.
    let canonical = render_prompt(prompt, args, types).map_err(render_error)?;
    if let Some(suffix) = rendered.strip_prefix(&canonical) {
        let suffix = suffix.trim();
        if !suffix.is_empty() {
            turn.push(LlmMessage {
                images: Vec::new(),
                role: "user".to_string(),
                content: suffix.to_string(),
            });
        }
    }

    Ok(MessageSegments {
        system,
        history,
        turn,
    })
}

fn is_prompt_image(value: &Value) -> bool {
    matches!(value, Value::Struct(s) if s.type_name().rsplit('.').next() == Some("PromptImage"))
}

/// Fill each `{param}` with the argument's JSON form, as the model is
/// shown it ([`to_model_text`]). An argument with no JSON form is an
/// error naming the parameter, never a fallback.
/// The template with each placeholder replaced by its argument, read once
/// through `corvid_ast::prompt_template`, as native code reads it. An
/// argument's text is placed as it is and never read again for
/// placeholders, so a person's input containing `{other}` stays those
/// characters.
fn render_template(template: &str, prompt: &IrPrompt, args: &[Value], types: &TypesById) -> Result<String, String> {
    let names: Vec<&str> = prompt.params.iter().map(|param| param.name.as_str()).collect();
    let mut out = String::with_capacity(template.len());
    for part in corvid_ast::prompt_template::template_parts(template, &names) {
        match part {
            corvid_ast::prompt_template::TemplatePart::Text(text) => out.push_str(text),
            corvid_ast::prompt_template::TemplatePart::Param(index) => {
                let (Some(param), Some(value)) = (prompt.params.get(index), args.get(index)) else {
                    return Err(format!("prompt `{}` was given too few arguments", prompt.name));
                };
                if is_prompt_image(value) {
                    out.push_str("[image]");
                } else {
                    let text = to_model_text(value, &param.ty, types)
                        .map_err(|e| format!("prompt argument `{}`: {e}", param.name))?;
                    out.push_str(&text);
                }
            }
        }
    }
    Ok(out)
}

/// The 46b-compatible flat form, used by the ensemble/adversarial
/// paths (no truncation there — the single-shot path in `cost.rs`
/// owns the context-window policy).
pub(super) fn render_messages(
    prompt: &IrPrompt,
    args: &[Value],
    rendered: &str,
    types: &TypesById,
) -> Vec<corvid_runtime::llm::LlmMessage> {
    build_message_segments(prompt, args, rendered, types, Span::new(0, 0))
        .map(|segments| segments.flatten())
        .unwrap_or_default()
}

/// The LLM judge shared by `assert judged` (evals) and the runtime
/// `with judged` output guard (slice 50l): score how well a value
/// satisfies the criteria, 0.0..=1.0. The judge call flows through
/// the normal LLM path — traced, cost-accounted, replay-substituted.
pub(crate) async fn judge_score(
    runtime: &corvid_runtime::Runtime,
    criteria: &str,
    rendered_value: &str,
) -> Result<f64, String> {
    let req = corvid_runtime::llm::LlmRequest {
        cache_point: None,
        declared_in: None,
        prompt: "__corvid_eval_judge".to_string(),
        model: String::new(),
        rendered: format!(
            "You are an evaluation judge. Score how well the VALUE satisfies the CRITERIA on a scale from 0.0 (not at all) to 1.0 (perfectly).\n\nCRITERIA: {criteria}\n\nVALUE:\n{rendered_value}\n\nRespond with the score."
        ),
        args: vec![
            serde_json::json!(criteria),
            serde_json::json!(rendered_value),
        ],
        output_schema: Some(serde_json::json!({
            "type": "object",
            "properties": {"score": {"type": "number"}},
            "required": ["score"],
        })),
        sampling: Default::default(),
        messages: Vec::new(),
    };
    let resp = runtime
        .call_llm(req)
        .await
        .map_err(|e| format!("judge call failed: {e}"))?;
    resp.value["score"]
        .as_f64()
        .or_else(|| resp.value.as_f64())
        .ok_or_else(|| format!("judge returned no numeric score: {}", resp.value))
}

/// The type a prompt's whole answer decodes to: a prompt that streams
/// items reads every item at once, `List<T>` (typed prompt streams TS-2);
/// any other stream reads its item type, and any other prompt its return
/// type.
pub(super) fn answer_type(return_ty: &Type) -> Type {
    match (corvid_prompt_format::streamed_item(return_ty), return_ty) {
        (Some(item), _) => Type::List(Box::new(item.clone())),
        (None, Type::Stream(inner)) => inner.as_ref().clone(),
        (None, other) => other.clone(),
    }
}

/// The answer's JSON as [`answer_type`] reads it: a typed stream is
/// answered `{"items": [...]}`, as `corvid_prompt_format::prompt_reply_schema`
/// asks, and read as its list. An answer of another shape is refused by
/// name, never read as one item.
pub(super) fn answer_json(return_ty: &Type, json: serde_json::Value) -> Result<serde_json::Value, String> {
    match corvid_prompt_format::streamed_item(return_ty) {
        Some(_) => match json {
            serde_json::Value::Object(mut map) if map.get(corvid_prompt_format::STREAM_ITEMS_KEY).is_some_and(serde_json::Value::is_array) => {
                Ok(map.remove(corvid_prompt_format::STREAM_ITEMS_KEY).unwrap_or_default())
            }
            other => Err(format!(
                "a stream of items is answered as {{\"{}\": [...]}}, and the answer was {other}",
                corvid_prompt_format::STREAM_ITEMS_KEY
            )),
        },
        None => Ok(json),
    }
}
