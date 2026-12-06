use super::llm_dispatch::call_llm_structured;
use super::*;
use crate::llm::mock::{bench_mock_dispatch_ns, bench_prompt_wait_ns};
use std::time::Instant;

// Typed prompt-dispatch bridges.
//
// One bridge per return type, mirroring the typed-ABI tool design.
// Each takes 4 CorvidString args (prompt name, signature string,
// rendered prompt body, model name) and returns the typed value.
//
// All four bridges follow the same shape internally:
//   1. Read CorvidString args as Rust Strings (borrow, no refcount poke).
//   2. Build a system prompt: function-signature context +
//      return-type-specific format instruction.
//   3. Loop up to CORVID_PROMPT_MAX_RETRIES (default 3):
//      a. Call the adapter via block_on.
//      b. Parse the response into the typed value.
//      c. On parse success, return.
//      d. On parse failure, capture last response for next retry's
//         stronger system prompt.
//   4. After max retries, stop with a clear message including the
//      last LLM response, or hold the outage when the program has a
//      `try` that catches it (recoverable failures TE-3c).
//
// String returns skip the parse-retry loop entirely (a String response
// is by definition parseable as String). The shape stays uniform so
// codegen has the same call pattern for every return type.
//
// Function-signature context is the inventive piece: the system
// prompt explicitly tells the LLM "you are a function with signature
// X — return the appropriate value." Codegen knows the signature at
// compile time and embeds it as a literal. Same prompt body, much
// better LLM behavior because the model has the type contract.
// ------------------------------------------------------------
/// One stage of a `progressive:` prompt, as the compiler writes it: the
/// stage's model, the confidence its answer must reach (none for the last
/// stage), and that model's resolved sampling.
#[derive(serde::Deserialize)]
struct ProgressiveStage {
    model: String,
    threshold: Option<f64>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    max_tokens: Option<u64>,
}

/// `route_arm` for a call whose model was chosen by name with no route
/// arm: a `rollout`'s variant or baseline.
const NAMED_WITHOUT_ARM: i64 = -3;

/// Choose a `rollout`'s model for one call of a prompt, as the interpreter
/// chooses it: the runtime's sample (the recorded one under replay) and
/// its `AbVariantChosen` record. Answers 1 for the variant and 0 for the
/// baseline. A choice that cannot be made stops the program with the
/// reason, or is held for a library's host.
///
/// # Safety
/// The strings must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_prompt_rollout_variant(
    prompt_name: CorvidString,
    variant: CorvidString,
    baseline: CorvidString,
    variant_percent: f64,
) -> i64 {
    let prompt_name = unsafe { borrow_corvid_string(&prompt_name) };
    let variant = unsafe { borrow_corvid_string(&variant) };
    let baseline = unsafe { borrow_corvid_string(&baseline) };
    match bridge().corvid_runtime().choose_rollout_recorded(prompt_name, variant, baseline, variant_percent) {
        Ok(chosen) => i64::from(std::ptr::eq(chosen, variant)),
        Err(e) => {
            panic_if_replay_runtime_error(&format!("corvid prompt `{prompt_name}` rollout replay failed"), &e);
            super::outage::fail(format!("corvid: prompt `{prompt_name}`: {e}"), None);
            0
        }
    }
}

/// Select the model for one call of a prompt with a `requires:` or an
/// `output_format:` and no route, as the interpreter selects it: the
/// cheapest model that qualifies, recorded as `ModelSelected`. An empty
/// requirement is none. Answers the model's name, which the caller owns;
/// a selection that cannot be made stops the program with the reason, or
/// is held for a library's host, and answers an empty name.
///
/// # Safety
/// The strings must be live Corvid strings.
#[no_mangle]
pub unsafe extern "C" fn corvid_prompt_select_by_requirements(
    prompt_name: CorvidString,
    capability: CorvidString,
    output_format: CorvidString,
    rendered: CorvidString,
    prompt_max_tokens: i64,
) -> CorvidString {
    let prompt_name = unsafe { borrow_corvid_string(&prompt_name) };
    let capability = unsafe { borrow_corvid_string(&capability) };
    let capability = (!capability.is_empty()).then_some(capability);
    let output_format = unsafe { borrow_corvid_string(&output_format) };
    let output_format = (!output_format.is_empty()).then_some(output_format);
    let rendered = unsafe { borrow_corvid_string(&rendered) };
    let completion = u64::try_from(prompt_max_tokens).unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
    let selected = bridge().corvid_runtime().select_cheapest_model_recorded(
        prompt_name,
        capability,
        output_format,
        crate::estimate_tokens(rendered),
        completion,
    );
    match selected {
        Ok(model) => crate::ffi_bridge::string_from_rust(model),
        Err(e) => {
            super::outage::fail(format!("corvid: prompt `{prompt_name}`: {e}"), None);
            crate::ffi_bridge::string_from_rust(String::new())
        }
    }
}

/// A native prompt call (native scalar boundaries B1b, and since the
/// scalar-reply slice every prompt): the request the interpreter makes,
/// the rendered prompt and `reply_schema`'s schema (none, for a `String`
/// reply), and the reply read with the public decoder through the plan the
/// compiler embedded. A reply that does not decode is retried exactly as
/// `with repair N` says, with the interpreter's retry text
/// (`corvid_runtime::prompt_repair_rendered`), so both tiers make the same
/// calls and a recording replays on either. The decoded value is written
/// to `payload`; a reply still unusable after the repairs stops the
/// program with the reason.
///
/// # Safety
/// The strings must be live Corvid strings; `args_ptr` holds `argc`
/// trace slots tagged by `arg_types`; `plan`, `plan_len` and `typeinfos`
/// as for `corvid_json_decode_typed`; `payload` a writable slot.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn corvid_prompt_call_typed(
    prompt_name: CorvidString,
    rendered: CorvidString,
    model: CorvidString,
    arg_types: CorvidString,
    argc: i64,
    args_ptr: i64,
    schema_json: CorvidString,
    repair_attempts: i64,
    declared_cost: CorvidString,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const std::ffi::c_void,
    payload: *mut i64,
    batch: i64,
    // The prompt's resolved sampling (`IrPrompt::sampling`): NaN, or a
    // negative token count, is the adapter's default.
    temperature: f64,
    top_p: f64,
    max_tokens: i64,
    // The route arm that chose `model`, or -1 when the prompt has no
    // route, and the prompt's own `max_tokens` (-1 when unset), which the
    // selection's cost estimate uses as the interpreter's does.
    route_arm: i64,
    prompt_max_tokens: i64,
    // 1 for a `cacheable: true` prompt: its first call goes through the
    // prompt-response cache, as the interpreter's does.
    cacheable: i64,
    // A `with judged "criteria" min S` guard: its criteria, and its floor
    // (NaN when the prompt has none).
    judge_criteria: CorvidString,
    judge_min: f64,
    // `with provider_cache`: how many bytes of the rendered prompt are its
    // fixed text, which the provider is asked to cache; -1 for none.
    cache_prefix_bytes: i64,
    // The prompt's `output_format:`, which a model chosen by a route arm
    // or a rollout must produce; empty for none.
    required_output_format: CorvidString,
    // `progressive:` stages as JSON, each `{"model", "threshold",
    // "temperature", "top_p", "max_tokens"}` with its model's resolved
    // sampling; empty when the prompt has none. And the prompt's declared
    // confidence, which an answer's confidence never exceeds.
    progressive: CorvidString,
    effect_confidence: f64,
    // The `adversarial:` prompt this call adjudicates for, or empty: its
    // two arguments are the proposal and the challenge, and its answer is
    // the verdict recorded under that prompt's name.
    adversarial_of: CorvidString,
) -> i64 {
    let sampling = crate::llm::SamplingParams {
        temperature: (!temperature.is_nan()).then_some(temperature),
        top_p: (!top_p.is_nan()).then_some(top_p),
        max_tokens: u64::try_from(max_tokens).ok(),
    };
    let bridge_start = Instant::now();
    let prompt_wait_before = bench_prompt_wait_ns();
    let mock_dispatch_before = bench_mock_dispatch_ns();
    let prompt_name = unsafe { borrow_corvid_string(&prompt_name) }.to_owned();
    let rendered = unsafe { read_corvid_string(rendered) };
    let model = unsafe { read_corvid_string(model) };
    let arg_tags = unsafe { borrow_corvid_string(&arg_types) };
    let llm_args = unsafe { crate::native_trace::decode_trace_values(arg_tags, argc, args_ptr) };
    let schema_text = unsafe { read_corvid_string(schema_json) };
    let schema: Option<serde_json::Value> = (!schema_text.is_empty()).then(|| {
        serde_json::from_str(&schema_text)
            .unwrap_or_else(|err| panic!("internal compiler error: prompt `{prompt_name}` schema is not JSON: {err}"))
    });
    let decode = |reply: serde_json::Value| unsafe {
        crate::ffi_bridge::typed_json::native_answer_from_model_reply(reply, plan, plan_len, typeinfos)
            .map_err(|reason| format!("prompt `{prompt_name}`: {reason}"))
    };
    let judge = (!judge_min.is_nan()).then(|| (unsafe { read_corvid_string(judge_criteria) }, judge_min));
    // The prompt's declared cost (`uses <effect>` with `cost:`), charged
    // for a call its model's price charges nothing, as the interpreter
    // charges it (exact money XM-2).
    let declared = (!unsafe { borrow_corvid_string(&declared_cost) }.is_empty())
        .then(|| unsafe { super::budget_exports::compiled_amount(&declared_cost) });
    let state = bridge();
    // A guarded route where no arm held fails as on the interpreter.
    if route_arm == -2 {
        record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
        let error = crate::RuntimeError::NoMatchingRoute { prompt: prompt_name.clone() };
        return fail(format!("corvid: prompt `{prompt_name}`: {error}"), None, payload);
    }
    // A routed prompt records which arm chose its model, through the
    // selection the interpreter makes too. A `rollout` (-3) chose its
    // model by name, with no arm.
    let selected_by = match route_arm {
        NAMED_WITHOUT_ARM => Some(None),
        arm => usize::try_from(arm).ok().map(Some),
    };
    if let Some(arm) = selected_by {
        let completion = u64::try_from(prompt_max_tokens).unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
        let required_output_format = unsafe { borrow_corvid_string(&required_output_format) };
        if let Err(e) = state.corvid_runtime().select_named_model_recorded(
            &prompt_name,
            &model,
            (!required_output_format.is_empty()).then_some(required_output_format),
            crate::estimate_tokens(&rendered),
            completion,
            arm,
            None,
        ) {
            record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
            return fail(format!("corvid: prompt `{prompt_name}`: {e}"), None, payload);
        }
    }
    // A `progressive` prompt asks each stage's model in turn and keeps the
    // first answer whose confidence reaches the stage's threshold, as the
    // interpreter does; any other prompt is one stage with no threshold.
    let stages: Vec<ProgressiveStage> = {
        let text = unsafe { borrow_corvid_string(&progressive) };
        if text.is_empty() {
            Vec::new()
        } else {
            serde_json::from_str(text)
                .unwrap_or_else(|err| panic!("internal compiler error: prompt `{prompt_name}` stages are not JSON: {err}"))
        }
    };
    let progressive_models: Vec<String> = stages.iter().map(|stage| stage.model.clone()).collect();
    let single = [ProgressiveStage { model: model.clone(), threshold: None, temperature: sampling.temperature, top_p: sampling.top_p, max_tokens: sampling.max_tokens }];
    let is_progressive = !stages.is_empty();
    let stages: &[ProgressiveStage] = if is_progressive { &stages } else { &single };
    let mut last_failure = String::new();
    'stages: for (stage_index, stage) in stages.iter().enumerate() {
    let model = stage.model.clone();
    let sampling = crate::llm::SamplingParams { temperature: stage.temperature, top_p: stage.top_p, max_tokens: stage.max_tokens };
    if is_progressive {
        let completion = u64::try_from(prompt_max_tokens).unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
        let required_output_format = unsafe { borrow_corvid_string(&required_output_format) };
        if let Err(e) = state.corvid_runtime().select_named_model_recorded(
            &prompt_name,
            &model,
            (!required_output_format.is_empty()).then_some(required_output_format),
            crate::estimate_tokens(&rendered),
            completion,
            None,
            Some(stage_index),
        ) {
            record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
            return fail(format!("corvid: prompt `{prompt_name}`: {e}"), None, payload);
        }
    }
    let mut attempt_rendered = rendered.clone();
    last_failure.clear();
    for attempt in 0..=repair_attempts.max(0) {
        // A repair retry asks again because the answer was unusable, so it
        // is never answered from the cache nor kept in it, as on the
        // interpreter.
        let through_cache = cacheable != 0 && attempt == 0;
        // Every attempt marks the same point, as on the interpreter.
        let cache_point = usize::try_from(cache_prefix_bytes).ok().map(|bytes| crate::llm::CachePoint::AfterPrefix { bytes });
        let mut reply_confidence = 1.0_f64;
        let reply = match call_llm_structured(state, &prompt_name, &model, &attempt_rendered, &llm_args, schema.as_ref(), batch != 0, through_cache, cache_point, sampling) {
            Ok(response) => {
                reply_confidence = response.confidence.unwrap_or(1.0);
                if let Some(declared) = declared {
                    // A price that cannot be read fails the call: never
                    // read as unpriced and charged the declared cost. A
                    // broken configuration is a deployment bug, not a
                    // provider outage, so no `try` takes it, as on the
                    // interpreter.
                    if let Err(e) = charge_declared_when_unpriced(state, &model, response.usage, declared) {
                        record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                        return fail(format!("corvid: prompt `{prompt_name}`: {e}"), None, payload);
                    }
                }
                response.value
            }
            Err(e) => {
                record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                super::outage::fail_error(format!("corvid: prompt `{prompt_name}`: {e}"), &e, &prompt_name);
                unsafe { payload.write(0) };
                return 0;
            }
        };
        match decode(reply.clone()) {
            Ok(answer) => {
                // A judge scores every decoded answer, as on the
                // interpreter: one below the floor is an unusable reply
                // the repairs retry, and a judge that cannot be asked
                // stops the call, never read as a pass.
                if let Some((criteria, min)) = &judge {
                    let shown = unsafe { crate::ffi_bridge::typed_json::judged_text(&answer, plan, plan_len, typeinfos) };
                    let runtime = state.corvid_runtime();
                    let scored = shown.and_then(|text| {
                        super::outage::within_deadline(&state.tokio_handle(), async {
                            crate::judged_guard::judge_score(&runtime, criteria, &text).await.map_err(crate::RuntimeError::Other)
                        })
                        .map_err(|e| match e {
                            crate::RuntimeError::Other(reason) => reason,
                            other => other.to_string(),
                        })
                    });
                    match scored {
                        Ok(score) if score < *min => {
                            answer.discard();
                            let feedback = crate::judged_guard::judged_guard_failure(&prompt_name, score, *min, criteria);
                            attempt_rendered = crate::prompt_repair_rendered(&rendered, &reply, &feedback);
                            last_failure = feedback;
                            continue;
                        }
                        Ok(_) => {}
                        Err(reason) => {
                            answer.discard();
                            record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                            let message = crate::judged_guard::judged_guard_could_not_run(&prompt_name, &reason);
                            return fail(format!("corvid: prompt `{prompt_name}`: {message}"), None, payload);
                        }
                    }
                }
                if is_progressive {
                    // The answer's confidence: the model's own, never above
                    // what the prompt declares.
                    let confidence = effect_confidence.min(reply_confidence);
                    match stage.threshold {
                        Some(threshold) if confidence < threshold => {
                            answer.discard();
                            state.corvid_runtime().record_progressive_escalation(&prompt_name, stage_index, confidence, threshold);
                            continue 'stages;
                        }
                        None if stage_index > 0 => {
                            state.corvid_runtime().record_progressive_exhausted(&prompt_name, progressive_models.clone());
                        }
                        _ => {}
                    }
                }
                // An adjudicator's answer is its pipeline's verdict: the
                // runtime reads and records it, as for the interpreter.
                let adversarial_of = unsafe { borrow_corvid_string(&adversarial_of) };
                if !adversarial_of.is_empty() {
                    let recorded = unsafe { crate::ffi_bridge::typed_json::answer_json(&answer, plan, plan_len, typeinfos) }
                        .map_err(crate::RuntimeError::Other)
                        .and_then(|verdict| {
                            let stage = |index: usize| llm_args.get(index).cloned().unwrap_or(serde_json::Value::Null);
                            state.corvid_runtime().record_adversarial_verdict(adversarial_of, &stage(0), &stage(1), &verdict)
                        });
                    if let Err(e) = recorded {
                        answer.discard();
                        record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                        return fail(format!("corvid: prompt `{adversarial_of}`: {e}"), None, payload);
                    }
                }
                unsafe { payload.write(answer.bits) };
                record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                return 0;
            }
            Err(feedback) => {
                attempt_rendered = crate::prompt_repair_rendered(&rendered, &reply, &feedback);
                last_failure = feedback;
            }
        }
    }
    // No attempt at this stage gave a usable answer: the call fails, as a
    // stage's failure fails it on the interpreter.
    break;
    }
    record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
    // A reply that never fits its type is an unusable reply: an outage
    // on both tiers.
    let unusable = format!("unusable reply: {last_failure}");
    let caught = super::outage::Caught::new(corvid_ast::FailureKind::Unusable, prompt_name.as_str(), &unusable);
    fail(format!("corvid: {unusable}"), Some(caught), payload)
}

/// Charges a call `declared` when its model's price charges nothing for
/// it, every budget open seeing it: the interpreter's rule
/// (`prompt_call_cost`), so a budget stops both tiers at the same call.
/// A price that cannot be read (a catalog error, or a cost past an exact
/// amount) is an error, never taken as unpriced: an embedded library
/// cannot refuse to start, so the call fails with it instead.
fn charge_declared_when_unpriced(
    state: &super::state::BridgeState,
    model: &str,
    usage: crate::llm::TokenUsage,
    declared: corvid_decimal::Decimal,
) -> Result<(), crate::RuntimeError> {
    let runtime = state.corvid_runtime();
    let model = if model.is_empty() { runtime.default_model().to_string() } else { model.to_string() };
    if runtime.model_call_cost(&model, usage)?.is_zero() {
        crate::observation_handles::record_llm_usage(crate::llm::TokenUsage::default(), declared);
    }
    Ok(())
}

/// A failed prompt call: stop the program with `message`, as the
/// interpreter stops with its error, or hold an outage the program can
/// catch and leave zero bits (recoverable failures TE-3c). A panic
/// cannot unwind out of this `extern "C"` bridge.
fn fail(message: String, caught: Option<super::outage::Caught>, payload: *mut i64) -> i64 {
    super::outage::fail(message, caught);
    unsafe { payload.write(0) };
    0
}
