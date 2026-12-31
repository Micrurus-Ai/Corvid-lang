#![deny(clippy::undocumented_unsafe_blocks)]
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
//      `try` that catches it.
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
/// One model an `ensemble` asks, with its resolved sampling.
#[derive(serde::Deserialize)]
struct EnsembleMember {
    model: String,
    temperature: Option<f64>,
    top_p: Option<f64>,
    max_tokens: Option<u64>,
}

/// An `ensemble`, as the compiler writes it: its members in order,
/// whether the vote is weighted by accuracy history, and the model a
/// disagreement is escalated to.
#[derive(serde::Deserialize)]
struct EnsemblePlan {
    members: Vec<EnsembleMember>,
    weighted: bool,
    escalation: Option<EnsembleMember>,
}

/// What every member of an ensemble is asked, and how its answer is
/// charged and recorded.
struct EnsembleCall<'a> {
    prompt: &'a str,
    rendered: &'a str,
    args: &'a [serde_json::Value],
    schema: Option<&'a serde_json::Value>,
    reply_type: Option<&'a str>,
    cacheable: bool,
    cache_point: Option<crate::llm::CachePoint>,
    messages: &'a [crate::llm::LlmMessage],
    declared: Option<corvid_decimal::Decimal>,
    effect_confidence: f64,
    calibrated: bool,
    required_output_format: Option<&'a str>,
    completion_tokens: u64,
    /// How many images the prompt sends: each member's choice counts them
    /// at that model's ceiling, as the interpreter's does.
    image_count: u64,
}

/// An ensemble's answer with its confidence and tokens, by the rule both
/// tiers use ([`crate::ensemble::ensemble_measure`]).
struct VotedAnswer {
    answer: crate::ffi_bridge::typed_json::NativeAnswer,
    confidence: f64,
    tokens: u64,
}

/// Why an ensemble gave no answer.
enum EnsembleFailure {
    /// The call cannot be made as configured; it stops the program.
    Stop(String),
    /// A member's call failed; an outage when the error is one.
    Call(crate::RuntimeError),
    /// A member's answer did not fit the prompt's type.
    Unusable(String, Option<crate::llm::recorded::RecordedSource>),
}

/// Ask an ensemble's members and answer with the vote's winner, as the
/// interpreter does: each member's model is selected and recorded in
/// order, all are asked at once, each answer is decoded (and its
/// correctness recorded for a `calibrated` prompt), the answers' texts are
/// voted on, and a disagreement is escalated to the configured model when
/// there is one. The vote is recorded. Answers the winner; every other
/// decoded answer is released.
fn ensemble_answer(
    state: &super::state::BridgeState,
    plan: &EnsemblePlan,
    call: &EnsembleCall<'_>,
    decode: &dyn Fn(serde_json::Value) -> Result<crate::ffi_bridge::typed_json::NativeAnswer, String>,
    shown: &dyn Fn(&crate::ffi_bridge::typed_json::NativeAnswer) -> Result<String, String>,
    answer_tokens: &dyn Fn(crate::llm::TokenUsage, &crate::ffi_bridge::typed_json::NativeAnswer) -> u64,
) -> Result<VotedAnswer, EnsembleFailure> {
    use crate::ffi_bridge::typed_json::NativeAnswer;
    let runtime = state.corvid_runtime();
    let select = |member: &EnsembleMember| {
        runtime
            .select_named_model_recorded(
                call.prompt,
                &member.model,
                call.required_output_format,
                crate::PromptSize::new(crate::estimate_tokens(call.rendered), call.image_count),
                call.completion_tokens,
                None,
                None,
            )
            .map_err(|e| EnsembleFailure::Stop(e.to_string()))
    };
    let request = |member: &EnsembleMember| crate::llm::LlmRequest {
        output_type: call.reply_type.map(str::to_string),
        cache_point: call.cache_point,
        declared_in: None,
        prompt: call.prompt.to_string(),
        model: member.model.clone(),
        rendered: call.rendered.to_string(),
        args: call.args.to_vec(),
        output_schema: call.schema.cloned(),
        sampling: crate::llm::SamplingParams { temperature: member.temperature, top_p: member.top_p, max_tokens: member.max_tokens },
        messages: call.messages.to_vec(),
    };
    for member in &plan.members {
        select(member)?;
    }
    // Every member is asked at once.
    let requests: Vec<crate::llm::LlmRequest> = plan.members.iter().map(&request).collect();
    let cacheable = call.cacheable;
    let asked = {
        let runtime = runtime.clone();
        let prompt = call.prompt.to_string();
        super::outage::within_deadline(&state.tokio_handle(), async move {
            let mut asking = tokio::task::JoinSet::new();
            let count = requests.len();
            for (index, request) in requests.into_iter().enumerate() {
                let runtime = runtime.clone();
                asking.spawn(async move { (index, runtime.call_llm_cacheable(request, cacheable).await) });
            }
            let mut answers: Vec<Option<Result<crate::llm::LlmResponse, crate::RuntimeError>>> = (0..count).map(|_| None).collect();
            while let Some(joined) = asking.join_next().await {
                let (index, answer) = joined
                    .map_err(|err| crate::RuntimeError::Other(format!("ensemble task for prompt `{prompt}` failed: {err}")))?;
                answers[index] = Some(answer);
            }
            Ok(answers.into_iter().map(|answer| answer.expect("every member answered")).collect::<Vec<_>>())
        })
    }
    .map_err(EnsembleFailure::Call)?;

    let discard = |answers: Vec<NativeAnswer>| answers.into_iter().for_each(NativeAnswer::discard);
    // One member's response: charged, decoded, and its correctness
    // recorded; answers the decoded value, its text for the vote, its
    // confidence (the model's, never above the prompt's) and its tokens.
    let take = |model: &str, response: crate::llm::LlmResponse| -> Result<(NativeAnswer, String, f64, u64), EnsembleFailure> {
        if let Some(declared) = call.declared.filter(|_| !response.from_cache) {
            charge_declared_when_unpriced(state, response.charged_model(model), declared).map_err(|e| EnsembleFailure::Stop(e.to_string()))?;
        }
        let recorded_from = response.recorded_from.clone();
        let usage = response.usage;
        let confidence = call.effect_confidence.min(response.confidence.unwrap_or(1.0));
        let answer = decode(response.value).map_err(|reason| EnsembleFailure::Unusable(reason, recorded_from))?;
        if let (true, Some(observed)) = (call.calibrated, response.calibration) {
            runtime.record_calibration(call.prompt, model, confidence, observed.actual_correct);
        }
        let tokens = answer_tokens(usage, &answer);
        match shown(&answer) {
            Ok(text) => Ok((answer, text, confidence, tokens)),
            Err(reason) => {
                answer.discard();
                Err(EnsembleFailure::Stop(reason))
            }
        }
    };
    let mut answers: Vec<NativeAnswer> = Vec::with_capacity(plan.members.len());
    let mut results: Vec<String> = Vec::with_capacity(plan.members.len());
    let mut measures: Vec<(f64, u64)> = Vec::with_capacity(plan.members.len());
    for (member, response) in plan.members.iter().zip(asked) {
        let taken = response.map_err(EnsembleFailure::Call).and_then(|response| take(&member.model, response));
        match taken {
            Ok((answer, text, confidence, used)) => {
                answers.push(answer);
                results.push(text);
                measures.push((confidence, used));
            }
            Err(failure) => {
                discard(answers);
                return Err(failure);
            }
        }
    }
    let members: Vec<String> = plan.members.iter().map(|member| member.model.clone()).collect();
    let (vote, weights) = runtime.ensemble_vote(call.prompt, &members, &results, plan.weighted);
    let disagreed = vote.agreement_rate < 1.0 - f64::EPSILON;
    let mut escalated_to = None;
    let mut escalated = None;
    let winner = match (&plan.escalation, disagreed) {
        (Some(escalation), true) => {
            // The members disagreed: the configured model decides.
            let decided = select(escalation).and_then(|model| {
                let runtime = runtime.clone();
                let request = request(escalation);
                super::outage::within_deadline(&state.tokio_handle(), async move { runtime.call_llm_cacheable(request, cacheable).await })
                    .map_err(EnsembleFailure::Call)
                    .and_then(|response| take(&model, response))
                    .map(|(answer, _, decided_confidence, used)| (answer, model, decided_confidence, used))
            });
            match decided {
                Ok((answer, model, decided_confidence, used)) => {
                    discard(answers);
                    escalated_to = Some(model);
                    escalated = Some((decided_confidence, used));
                    answer
                }
                Err(failure) => {
                    discard(answers);
                    return Err(failure);
                }
            }
        }
        _ => {
            let index = results.iter().position(|result| result == &vote.winner).expect("the winner is one of the results");
            let winner = answers.swap_remove(index);
            discard(answers);
            winner
        }
    };
    runtime.record_ensemble_vote(call.prompt, members, results, &vote, weights, escalated_to);
    let measure = crate::ensemble::ensemble_measure(&measures, vote.agreement_rate, escalated);
    Ok(VotedAnswer { answer: winner, confidence: measure.confidence, tokens: measure.tokens })
}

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
    // SAFETY: `prompt_name` is a live Corvid string, as this function's
    // `# Safety` requires, and the borrow ends before it returns.
    let prompt_name = unsafe { borrow_corvid_string(&prompt_name) };
    // SAFETY: `variant` is a live Corvid string, as this function's
    // `# Safety` requires.
    let variant = unsafe { borrow_corvid_string(&variant) };
    // SAFETY: `baseline` is a live Corvid string, as this function's
    // `# Safety` requires.
    let baseline = unsafe { borrow_corvid_string(&baseline) };
    match bridge().corvid_runtime().choose_rollout_recorded(prompt_name, variant, baseline, variant_percent) {
        Ok(chosen) => i64::from(std::ptr::eq(chosen, variant)),
        Err(e) => {
            stop_if_replay_failed(&format!("corvid prompt `{prompt_name}` rollout replay failed"), &e);
            super::outage::fail(prompt_failure(&prompt_name, &e), None);
            0
        }
    }
}

/// Select the model for one call of a prompt with a `requires:` or an
/// `output_format:` and no route, as the interpreter selects it: the
/// cheapest model that qualifies, each counting the prompt's `images` at
/// its own ceiling, recorded as `ModelSelected`. An empty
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
    images: i64,
) -> CorvidString {
    // SAFETY: `prompt_name` is a live Corvid string, as this function's
    // `# Safety` requires, and the borrow ends before it returns.
    let prompt_name = unsafe { borrow_corvid_string(&prompt_name) };
    // SAFETY: `capability` is a live Corvid string, as this function's
    // `# Safety` requires.
    let capability = unsafe { borrow_corvid_string(&capability) };
    let capability = (!capability.is_empty()).then_some(capability);
    // SAFETY: `output_format` is a live Corvid string, as this function's
    // `# Safety` requires.
    let output_format = unsafe { borrow_corvid_string(&output_format) };
    let output_format = (!output_format.is_empty()).then_some(output_format);
    // SAFETY: `rendered` is a live Corvid string, as this function's
    // `# Safety` requires.
    let rendered = unsafe { borrow_corvid_string(&rendered) };
    let completion = u64::try_from(prompt_max_tokens).unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
    let selected = bridge().corvid_runtime().select_cheapest_model_recorded(
        prompt_name,
        capability,
        output_format,
        crate::PromptSize::new(crate::estimate_tokens(rendered), u64::try_from(images).unwrap_or(0)),
        completion,
    );
    match selected {
        Ok(model) => crate::ffi_bridge::string_from_rust(model),
        Err(e) => {
            super::outage::fail(prompt_failure(&prompt_name, &e), None);
            crate::ffi_bridge::string_from_rust(String::new())
        }
    }
}

/// A native prompt call (native scalar boundaries B1b, and since the
/// scalar-reply slice every prompt): the request the interpreter makes,
/// the rendered prompt and `reply_schema`'s schema (none, for a `String`
/// reply), and the reply read with the public decoder through the plan the
/// compiler embedded. A reply that does not decode is retried exactly as
/// `with repair N` says, as the interpreter retries it: with its retry
/// text (`corvid_runtime::prompt_repair_rendered`), or, for a prompt that
/// takes functions, as the conversation's next turns
/// (`prompt_functions::converse_blocking_again`). So both tiers make the
/// same calls and a recording replays on either. The decoded value is written
/// to `payload`; a reply still unusable after the repairs stops the
/// program with the reason.
///
/// # Safety
/// The strings must be live Corvid strings; `args_ptr` holds `argc`
/// trace slots tagged by `arg_types`; `plan`, `plan_len` and `typeinfos`
/// as for `corvid_json_decode_typed`; `payload` a writable slot.
/// `messages_ptr` holds `message_count` Corvid strings, one per role in
/// `message_roles`; `functions` holds `function_count` rows laid out as
/// `prompt_functions_native` says, each alive for the call; `place` is
/// null or `place_len` bytes of static text in the binary; `answer_facts`
/// is null or two writable floats.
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
    // The name of the type the reply is read as; empty when it has no
    // schema. Part of no identity: a replay names it when it changes.
    reply_type: CorvidString,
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
    // An `ensemble` as JSON: `{"members": [..], "weighted": bool,
    // "escalation": member or null}`, each member `{"model",
    // "temperature", "top_p", "max_tokens"}`; empty for none. And 1 for a
    // `calibrated` prompt, whose answers' correctness is recorded.
    ensemble: CorvidString,
    calibrated: i64,
    // The prompt's `system:`, `user:` and `assistant:` messages: their
    // roles as a JSON array, how many there are, and their rendered texts
    // as Corvid strings.
    message_roles: CorvidString,
    message_count: i64,
    messages_ptr: i64,
    // Which argument is the conversation's history (-1 for none), and the
    // context window each declared model states, as a JSON object by name.
    history_arg: i64,
    context_windows: CorvidString,
    // Where to write the answer's confidence and its tokens, as two
    // floats, for a streamed prompt answered whole, which is held to its
    // limits before its stream yields it; null for any other prompt.
    answer_facts: *mut f64,
    // A streamed prompt's `escalate_to` model with its resolved sampling,
    // as JSON `{"model", "temperature", "top_p", "max_tokens"}` (empty
    // for none), and the `min_confidence` below which an answer is handed
    // to it (NaN when unset).
    escalate: CorvidString,
    min_confidence: f64,
    // 1 for a stream of typed items answered whole: the reply is
    // `{"items": [...]}`, read as its list, as on the interpreter.
    items_answer: i64,
    // The functions the model may call, as rows of
    // `prompt_functions_native`'s table, and how many; none for a prompt
    // that takes no function.
    functions: *const i64,
    function_count: i64,
    // Where the call is written, in its source file: a function-calling
    // prompt's conversation is named by it in a durable job's journal, as
    // on the interpreter.
    call_start: i64,
    call_end: i64,
    // The lines that show where the call is written, static text in the
    // binary, or null: a failure nothing catches is shown in them, as the
    // interpreter shows it.
    place: *const u8,
    place_len: i64,
    // The prompt's image parameters, as a JSON array of `[position, name]`
    // pairs; empty when it takes none. Each is sent as an image part on the
    // user's message, as on the interpreter.
    image_params: CorvidString,
) -> i64 {
    // A failure already held in this statement (an argument outside its
    // refinement, in a library) means the model is never asked.
    if super::outage::library_stop_held() {
        // SAFETY: `payload` is the writable slot the caller passes (this function's `# Safety`).
        unsafe { payload.write(0) };
        return 0;
    }
    // SAFETY: `prompt_name` is a live Corvid string (this function's
    // `# Safety`); the text is copied out at once.
    let prompt_name = unsafe { borrow_corvid_string(&prompt_name) }.to_owned();
    // SAFETY: `place` is null or `place_len` bytes of static text in the
    // binary, as this function's `# Safety` requires and `static_place` needs.
    let place = unsafe { super::outage::static_place(place, place_len) };
    // Every failure below is worded by `prompt_failure` or as an unusable
    // reply; one that ends the program is shown at the call. It stops the
    // program, as the interpreter stops with its error, or holds an outage
    // the program can catch and leaves zero bits. A panic cannot unwind out of this `extern "C"` bridge.
    let fail = |message: String, caught: Option<super::outage::Caught>, payload: *mut i64| {
        super::outage::fail_shown(super::outage::shown_at(message, &prompt_name, place), caught);
        // SAFETY: every call passes this function's own `payload`, the
        // writable slot its caller guarantees (this function's `# Safety`).
        unsafe { payload.write(0) };
        0
    };
    // A run its person cancelled, or an arm its group cancelled, asks the
    // model nothing more, as on the interpreter.
    if !super::before_model_call(&prompt_name) {
        // SAFETY: `payload` is the writable slot the caller passes (this function's `# Safety`).
        unsafe { payload.write(0) };
        return 0;
    }
    let sampling = crate::llm::SamplingParams {
        temperature: (!temperature.is_nan()).then_some(temperature),
        top_p: (!top_p.is_nan()).then_some(top_p),
        max_tokens: u64::try_from(max_tokens).ok(),
    };
    let bridge_start = Instant::now();
    let prompt_wait_before = bench_prompt_wait_ns();
    let mock_dispatch_before = bench_mock_dispatch_ns();
    // SAFETY: `rendered` is a live Corvid string (this function's `# Safety`);
    // `read_corvid_string` copies its bytes and leaves the caller's reference alone.
    let rendered = unsafe { read_corvid_string(rendered) };
    // SAFETY: `model` is a live Corvid string (this function's `# Safety`);
    // its bytes are copied and the caller's reference is untouched.
    let model = unsafe { read_corvid_string(model) };
    // SAFETY: `arg_types` is a live Corvid string (this function's `# Safety`).
    let arg_tags = unsafe { borrow_corvid_string(&arg_types) };
    // SAFETY: the caller guarantees `args_ptr` holds `argc` trace slots tagged
    // by `arg_types` (this function's `# Safety`), which is what
    // `decode_trace_values` reads; it checks the count and a null pointer itself.
    let llm_args = unsafe { crate::native_trace::decode_trace_values(arg_tags, argc, args_ptr) };
    // SAFETY: `schema_json` is a live Corvid string (this function's `# Safety`);
    // its bytes are copied.
    let schema_text = unsafe { read_corvid_string(schema_json) };
    let schema: Option<serde_json::Value> = (!schema_text.is_empty()).then(|| {
        serde_json::from_str(&schema_text)
            .unwrap_or_else(|err| panic!("internal compiler error: prompt `{prompt_name}` schema is not JSON: {err}"))
    });
    // SAFETY: `reply_type` is a live Corvid string (this function's `# Safety`);
    // its bytes are copied.
    let reply_type = unsafe { read_corvid_string(reply_type) };
    let reply_type = (!reply_type.is_empty()).then_some(reply_type);
    let decode = |reply: serde_json::Value| {
        let reply = if items_answer != 0 {
            corvid_prompt_format::items_of_whole_answer(reply).map_err(|reason| format!("prompt `{prompt_name}`: {reason}"))?
        } else {
            reply
        };
        // SAFETY: `plan`, `plan_len` and `typeinfos` are as for
        // `corvid_json_decode_typed`, as this function's `# Safety` requires, and
        // the closure runs only while this call does.
        unsafe { crate::ffi_bridge::typed_json::native_answer_from_model_reply(reply, plan, plan_len, typeinfos) }
            .map_err(|reason| format!("prompt `{prompt_name}`: {reason}"))
    };
    // SAFETY: `judge_criteria` is a live Corvid string (this function's
    // `# Safety`); its bytes are copied.
    let judge = (!judge_min.is_nan()).then(|| (unsafe { read_corvid_string(judge_criteria) }, judge_min));
    // The prompt's declared cost (`uses <effect>` with `cost:`), charged
    // for a call its model's price charges nothing, as the interpreter
    // charges it.
    // SAFETY: `declared_cost` is a live Corvid string (this function's
    // `# Safety`), which is all `borrow_corvid_string` and `compiled_amount` need.
    let declared = (!unsafe { borrow_corvid_string(&declared_cost) }.is_empty())
        .then(|| unsafe { super::budget_exports::compiled_amount(&declared_cost) });
    let state = bridge();
    // The conversation: the system messages, the history an argument
    // holds, and the turn.
    let history_index = usize::try_from(history_arg).ok();
    // The images the prompt's image parameters hold, read and checked as
    // the interpreter reads them; one that is not an image stops the call.
    // SAFETY: `image_params` is a live Corvid string (this function's
    // `# Safety`), which is what `images_of` requires.
    let images = match unsafe { super::prompt_conversation::images_of(&prompt_name, &image_params, &llm_args) } {
        Ok(images) => images,
        Err(message) => {
            fail(message, None, payload);
            return 0;
        }
    };
    // What a route's model is estimated at counts each image at its ceiling.
    let image_count = images.len() as u64;
    // SAFETY: `message_roles` is a live Corvid string holding the roles, and
    // `messages_ptr` holds `message_count` Corvid strings, one per role, as
    // this function's `# Safety` requires and `conversation_of` needs.
    let conversation = unsafe {
        super::prompt_conversation::conversation_of(&prompt_name, &message_roles, message_count, messages_ptr, history_arg, &llm_args, &rendered, images)
    };
    // A conversation with a history is recorded as its role-labeled text.
    let rendered = if history_index.is_some() { conversation.concat() } else { rendered };
    // An ensemble's members are sent the whole conversation, or none of it
    // when its history names a role no model accepts, as on the
    // interpreter.
    let messages = if conversation.invalid_history_role().is_some() { Vec::new() } else { conversation.flatten() };
    // SAFETY: `context_windows` is a live Corvid string (this function's
    // `# Safety`), which is what `context_windows_of` requires.
    let windows = unsafe { super::prompt_conversation::context_windows_of(&prompt_name, &context_windows) };
    // Where the provider is asked to cache: after the first bytes of the
    // prompt's text, or (-2) after its system messages.
    let cache_point = match cache_prefix_bytes {
        -2 => Some(crate::llm::CachePoint::AfterSystem),
        bytes => usize::try_from(bytes).ok().map(|bytes| crate::llm::CachePoint::AfterPrefix { bytes }),
    };
    // An answer's tokens, as the interpreter counts them: the provider's
    // count, or an estimate from the answer's text. One rule for a single
    // answer and for each of an ensemble's.
    let answer_tokens = |usage: crate::llm::TokenUsage, answer: &crate::ffi_bridge::typed_json::NativeAnswer| {
        if usage.completion_tokens > 0 {
            u64::from(usage.completion_tokens)
        } else if usage.total_tokens > 0 {
            u64::from(usage.total_tokens)
        } else {
            // SAFETY: `answer` was decoded through this same plan and is still live
            // (every caller passes an answer it has not yet discarded); `plan`,
            // `plan_len` and `typeinfos` are as this function's `# Safety` requires.
            let text = unsafe { crate::ffi_bridge::typed_json::answer_json(answer, plan, plan_len, typeinfos) }
                .map(|json| json.to_string())
                .unwrap_or_default();
            crate::estimate_tokens(&text)
        }
    };
    // An `ensemble` asks every member at once and votes, as the
    // interpreter does; it is the whole call.
    // SAFETY: `ensemble` is a live Corvid string (this function's `# Safety`).
    let ensemble_text = unsafe { borrow_corvid_string(&ensemble) };
    if !ensemble_text.is_empty() {
        let members: EnsemblePlan = serde_json::from_str(ensemble_text)
            .unwrap_or_else(|err| panic!("internal compiler error: prompt `{prompt_name}` ensemble is not JSON: {err}"));
        // SAFETY: `required_output_format` is a live Corvid string (this function's
        // `# Safety`).
        let required_output_format = unsafe { borrow_corvid_string(&required_output_format) };
        let call = EnsembleCall {
            prompt: &prompt_name,
            rendered: &rendered,
            args: &llm_args,
            schema: schema.as_ref(),
            reply_type: reply_type.as_deref(),
            cacheable: cacheable != 0,
            cache_point,
            messages: &messages,
            declared,
            effect_confidence,
            calibrated: calibrated != 0,
            required_output_format: (!required_output_format.is_empty()).then_some(required_output_format),
            completion_tokens: u64::try_from(prompt_max_tokens).unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE),
            image_count,
        };
        // SAFETY: `ensemble_answer` shows only answers it decoded through this
        // plan and has not discarded; `plan`, `plan_len` and `typeinfos` are as
        // this function's `# Safety` requires.
        let shown = |answer: &crate::ffi_bridge::typed_json::NativeAnswer| unsafe {
            crate::ffi_bridge::typed_json::judged_text(answer, plan, plan_len, typeinfos)
        };
        let outcome = ensemble_answer(state, &members, &call, &decode, &shown, &answer_tokens);
        record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
        return match outcome {
            Ok(voted) => {
                // The ensemble's confidence and tokens, which a stream's
                // `min_confidence` and `max_tokens` are held to.
                if !answer_facts.is_null() {
                    // SAFETY: `answer_facts` is not null (checked above), and the caller
                    // passes it, when not null, as two writable floats (this function's
                    // `# Safety`).
                    unsafe {
                        answer_facts.write(voted.confidence);
                        answer_facts.add(1).write(voted.tokens as f64);
                    }
                }
                // SAFETY: `payload` is the writable slot the caller passes (this function's `# Safety`).
                unsafe { payload.write(voted.answer.bits) };
                0
            }
            Err(EnsembleFailure::Stop(message)) => fail(prompt_failure(&prompt_name, &message), None, payload),
            Err(EnsembleFailure::Call(e)) => {
                super::outage::fail_error_at(prompt_failure(&prompt_name, &e), &e, &prompt_name, place);
                // SAFETY: `payload` is the writable slot the caller passes (this function's `# Safety`).
                unsafe { payload.write(0) };
                0
            }
            Err(EnsembleFailure::Unusable(reason, recorded_from)) => {
                let (stop, caught) = refused_reply(&prompt_name, &reason, recorded_from.as_ref());
                fail(stop, Some(caught), payload)
            }
        };
    }
    // A guarded route where no arm held fails as on the interpreter.
    if route_arm == -2 {
        record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
        let error = crate::RuntimeError::NoMatchingRoute { prompt: prompt_name.clone() };
        return fail(prompt_failure(&prompt_name, &error), None, payload);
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
        // SAFETY: `required_output_format` is a live Corvid string (this function's
        // `# Safety`).
        let required_output_format = unsafe { borrow_corvid_string(&required_output_format) };
        if let Err(e) = state.corvid_runtime().select_named_model_recorded(
            &prompt_name,
            &model,
            (!required_output_format.is_empty()).then_some(required_output_format),
            crate::PromptSize::new(crate::estimate_tokens(&rendered), image_count),
            completion,
            arm,
            None,
        ) {
            record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
            return fail(prompt_failure(&prompt_name, &e), None, payload);
        }
    }
    // A `progressive` prompt asks each stage's model in turn and keeps the
    // first answer whose confidence reaches the stage's threshold, as the
    // interpreter does; any other prompt is one stage with no threshold.
    let stages: Vec<ProgressiveStage> = {
        // SAFETY: `progressive` is a live Corvid string (this function's `# Safety`).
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
    // Where the last refused reply was read from, when it was a recorded
    // answer: the stop after the last retry names its line.
    let mut last_recorded_from: Option<crate::llm::recorded::RecordedSource> = None;
    'stages: for (stage_index, stage) in stages.iter().enumerate() {
    let model = stage.model.clone();
    let sampling = crate::llm::SamplingParams { temperature: stage.temperature, top_p: stage.top_p, max_tokens: stage.max_tokens };
    if is_progressive {
        let completion = u64::try_from(prompt_max_tokens).unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
        // SAFETY: `required_output_format` is a live Corvid string (this function's
        // `# Safety`).
        let required_output_format = unsafe { borrow_corvid_string(&required_output_format) };
        if let Err(e) = state.corvid_runtime().select_named_model_recorded(
            &prompt_name,
            &model,
            (!required_output_format.is_empty()).then_some(required_output_format),
            crate::PromptSize::new(crate::estimate_tokens(&rendered), image_count),
            completion,
            None,
            Some(stage_index),
        ) {
            record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
            return fail(prompt_failure(&prompt_name, &e), None, payload);
        }
    }
    // The conversation as this stage's model is sent it: history is
    // dropped oldest-first to fit the model's declared context window,
    // and one that cannot fit, or names a role no model accepts, fails
    // the call, as on the interpreter.
    let reserve = sampling.max_tokens.unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
    let (stage_rendered, stage_messages) = match super::prompt_conversation::as_sent_to_model(&conversation, &prompt_name, &rendered, windows.get(state.corvid_runtime().answering_model(&model)).copied(), reserve) {
        Ok(sent) => sent,
        Err(super::prompt_conversation::ConversationRefusal::InvalidRole(message)) => {
            record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
            return fail(message, None, payload);
        }
        Err(super::prompt_conversation::ConversationRefusal::Window(e)) => {
            record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
            super::outage::fail_error_at(prompt_failure(&prompt_name, &e), &e, &prompt_name, place);
            // SAFETY: `payload` is the writable slot the caller passes (this function's `# Safety`).
            unsafe { payload.write(0) };
            return 0;
        }
    };
    let mut attempt_rendered = stage_rendered;
    last_failure.clear();
    // A prompt that takes functions holds its first attempt as a
    // conversation, in which the model may call them, through the one loop
    // both engines run. The conversation is kept: a repair retry is its
    // next turns, the refused answer and what refused it, with the
    // functions and every result they gave, as on the interpreter.
    let runtime = state.corvid_runtime();
    let function_request = (function_count > 0).then(|| crate::llm::LlmRequest {
        output_type: reply_type.clone(),
        prompt: prompt_name.clone(),
        model: model.clone(),
        rendered: attempt_rendered.clone(),
        args: llm_args.clone(),
        output_schema: schema.clone(),
        sampling,
        messages: stage_messages.clone(),
        cache_point,
        declared_in: None,
    });
    let mut called = if function_count > 0 {
        // SAFETY: the caller guarantees `functions` holds `function_count` rows
        // laid out as `prompt_functions_native` says, each alive for the call
        // (this function's `# Safety`), which is what `NativeFunctions::read` requires.
        match unsafe { super::prompt_functions_native::NativeFunctions::read(state, &model, declared, functions, function_count) } {
            Ok(called) => Some(called),
            Err(nameless) => {
                record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                return fail(prompt_failure(&prompt_name, &nameless), None, payload);
            }
        }
    } else {
        None
    };
    let mut kept: Option<crate::prompt_functions::Conversation<'_>> = None;
    // The answer the last attempt gave and why it was refused, for the
    // conversation's next turns.
    let mut refused: Option<(serde_json::Value, crate::RefusedBy, String)> = None;
    for attempt in 0..=repair_attempts.max(0) {
        // A repair retry asks again because the answer was unusable, so it
        // is never answered from the cache nor kept in it, as on the
        // interpreter.
        let through_cache = cacheable != 0 && attempt == 0;
        // Every attempt marks the same cache point, as on the interpreter.
        // A retry sends what the one rule both engines retry by says
        // (`conversation::retry_messages`): a prompt with an image keeps it.
        let retry_messages;
        let attempt_messages: &[crate::llm::LlmMessage] = if attempt == 0 {
            &stage_messages
        } else {
            retry_messages = crate::conversation::retry_messages(&stage_messages, &rendered, &attempt_rendered);
            &retry_messages
        };
        let reply_confidence;
        let reply_calibration;
        let reply_usage;
        let reply_recorded_from;
        let asked = if let (Some(request), Some(called)) = (function_request.as_ref(), called.as_mut()) {
            let span = (usize::try_from(call_start).unwrap_or(0), usize::try_from(call_end).unwrap_or(0));
            let ask = |conversation: &crate::prompt_functions::Conversation<'_>| super::outage::within_deadline(&state.tokio_handle(), conversation.ask());
            let conversed = match (kept.as_mut(), refused.take()) {
                (Some(conversation), Some((reply, refused_by, feedback))) => {
                    crate::prompt_functions::converse_blocking_again(conversation, &reply, refused_by, &feedback, called, ask)
                }
                _ => crate::prompt_functions::converse_blocking_and_keep(&runtime, request, &model, batch != 0, span, called, ask).map(|(answer, conversation)| {
                    kept = Some(conversation);
                    answer
                }),
            };
            match conversed {
                Ok(response) => Ok(response),
                Err(crate::prompt_functions::ConversationStop::Runtime(e)) => Err(e),
                Err(crate::prompt_functions::ConversationStop::Refused(message)) => {
                    record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                    return fail(super::prompt_functions_native::refused(&prompt_name, &message), None, payload);
                }
                Err(crate::prompt_functions::ConversationStop::Engine(super::prompt_functions_native::NativeStop::Charge(e))) => {
                    record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                    return fail(prompt_failure(&prompt_name, &e), None, payload);
                }
                // The function's own failure is already held for the
                // program, or has stopped it.
                Err(crate::prompt_functions::ConversationStop::Engine(super::prompt_functions_native::NativeStop::FunctionFailed)) => {
                    record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                    // SAFETY: `payload` is the writable slot the caller passes (this function's `# Safety`).
                    unsafe { payload.write(0) };
                    return 0;
                }
            }
        } else {
            call_llm_structured(state, &prompt_name, &model, &attempt_rendered, &llm_args, schema.as_ref(), reply_type.as_deref(), batch != 0, through_cache, cache_point, attempt_messages, sampling)
        };
        let reply = match asked {
            Ok(response) => {
                reply_confidence = response.confidence.unwrap_or(1.0);
                reply_calibration = response.calibration;
                reply_usage = response.usage;
                reply_recorded_from = response.recorded_from.clone();
                if let Some(declared) = declared.filter(|_| !response.from_cache) {
                    // A price that cannot be read fails the call: never
                    // read as unpriced and charged the declared cost. A
                    // broken configuration is a deployment bug, not a
                    // provider outage, so no `try` takes it, as on the
                    // interpreter.
                    if let Err(e) = charge_declared_when_unpriced(state, response.charged_model(&model), declared) {
                        record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                        return fail(prompt_failure(&prompt_name, &e), None, payload);
                    }
                }
                response.value
            }
            Err(e) => {
                record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                super::outage::fail_error_at(prompt_failure(&prompt_name, &e), &e, &prompt_name, place);
                // SAFETY: `payload` is the writable slot the caller passes (this function's `# Safety`).
                unsafe { payload.write(0) };
                return 0;
            }
        };
        match decode(reply.clone()) {
            Ok(answer) => {
                // A `calibrated` prompt records each decoded answer's
                // confidence against whether it was correct, as the
                // interpreter does.
                if let (true, Some(observed)) = (calibrated != 0, reply_calibration) {
                    state.corvid_runtime().record_calibration(&prompt_name, &model, effect_confidence.min(reply_confidence), observed.actual_correct);
                }
                // A judge scores every decoded answer, as on the
                // interpreter: one below the floor is an unusable reply
                // the repairs retry, and a judge that cannot be asked
                // stops the call, never read as a pass.
                if let Some((criteria, min)) = &judge {
                    // SAFETY: `answer` was just decoded through this plan and is not yet
                    // discarded; `plan`, `plan_len` and `typeinfos` are as this function's
                    // `# Safety` requires.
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
                            attempt_rendered = crate::prompt_repair_rendered(&rendered, &reply, crate::RefusedBy::Judge, &feedback);
                            refused = Some((reply, crate::RefusedBy::Judge, feedback.clone()));
                            last_failure = feedback;
                            // A judge's refusal is not a mistake in the file.
                            last_recorded_from = None;
                            continue;
                        }
                        Ok(_) => {}
                        Err(reason) => {
                            answer.discard();
                            record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                            let message = crate::judged_guard::judged_guard_could_not_run(&prompt_name, &reason);
                            return fail(prompt_failure(&prompt_name, &message), None, payload);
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
                // SAFETY: `adversarial_of` is a live Corvid string (this function's
                // `# Safety`).
                let adversarial_of = unsafe { borrow_corvid_string(&adversarial_of) };
                if !adversarial_of.is_empty() {
                    // SAFETY: `answer` was decoded through this plan and is not yet
                    // discarded; `plan`, `plan_len` and `typeinfos` are as this function's
                    // `# Safety` requires.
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
                let mut answer = answer;
                if !answer_facts.is_null() {
                    // As the interpreter computes them: the model's
                    // confidence, never above what the prompt declares,
                    // and the provider's count of the answer's tokens, or
                    // an estimate from the answer's text.
                    let mut confidence = effect_confidence.min(reply_confidence);
                    let mut tokens = answer_tokens(reply_usage, &answer);
                    // `escalate_to`: an answer below the prompt's floor is
                    // handed to the stronger model to continue, once, as on
                    // the interpreter. The runtime records the upgrade and
                    // writes the continuation both tiers send.
                    // SAFETY: `escalate` is a live Corvid string (this function's `# Safety`).
                    let escalation = unsafe { borrow_corvid_string(&escalate) };
                    if !escalation.is_empty() && !min_confidence.is_nan() && confidence < min_confidence {
                        let to: EnsembleMember = serde_json::from_str(escalation)
                            .unwrap_or_else(|err| panic!("internal compiler error: prompt `{prompt_name}` escalation is not JSON: {err}"));
                        let runtime = state.corvid_runtime();
                        // SAFETY: `answer` was decoded through this plan and is discarded only
                        // on the next line; `plan`, `plan_len` and `typeinfos` are as this
                        // function's `# Safety` requires.
                        let partial = unsafe { crate::ffi_bridge::typed_json::answer_json(&answer, plan, plan_len, typeinfos) };
                        answer.discard();
                        // SAFETY: `required_output_format` is a live Corvid string (this function's
                        // `# Safety`).
                        let required_output_format = unsafe { borrow_corvid_string(&required_output_format) };
                        let completion = u64::try_from(prompt_max_tokens).unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
                        let selected = partial.map_err(crate::RuntimeError::Other).and_then(|partial| {
                            let continuation = crate::Runtime::stream_continuation(&rendered, &partial);
                            let model = runtime.select_named_model_recorded(
                                &prompt_name,
                                &to.model,
                                (!required_output_format.is_empty()).then_some(required_output_format),
                                crate::PromptSize::new(crate::estimate_tokens(&continuation), image_count),
                                completion,
                                None,
                                None,
                            )?;
                            runtime.escalate_stream_recorded(&prompt_name, &model, &rendered, confidence, min_confidence, &partial);
                            Ok((model, continuation))
                        });
                        let (stronger, continuation) = match selected {
                            Ok(selected) => selected,
                            Err(e) => {
                                record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                                return fail(prompt_failure(&prompt_name, &e), None, payload);
                            }
                        };
                        let stronger_sampling = crate::llm::SamplingParams { temperature: to.temperature, top_p: to.top_p, max_tokens: to.max_tokens };
                        // The conversation goes with the continuation, image
                        // included, fitted to the stronger model's window,
                        // as on the interpreter.
                        let stronger_reserve = stronger_sampling.max_tokens.unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
                        let stronger_window = windows.get(runtime.answering_model(&stronger)).copied();
                        let (continuation, continued_messages) =
                            match super::prompt_conversation::as_sent_to_model(&conversation.continued(&rendered, &continuation), &prompt_name, &continuation, stronger_window, stronger_reserve) {
                                Ok(sent) => sent,
                                Err(super::prompt_conversation::ConversationRefusal::InvalidRole(message)) => {
                                    record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                                    return fail(message, None, payload);
                                }
                                Err(super::prompt_conversation::ConversationRefusal::Window(e)) => {
                                    record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                                    super::outage::fail_error_at(prompt_failure(&prompt_name, &e), &e, &prompt_name, place);
                                    // SAFETY: `payload` is the writable slot the caller passes (this function's `# Safety`).
                                    unsafe { payload.write(0) };
                                    return 0;
                                }
                            };
                        let response = match call_llm_structured(state, &prompt_name, &stronger, &continuation, &llm_args, schema.as_ref(), reply_type.as_deref(), false, false, cache_point, &continued_messages, stronger_sampling) {
                            Ok(response) => response,
                            Err(e) => {
                                record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                                super::outage::fail_error_at(prompt_failure(&prompt_name, &e), &e, &prompt_name, place);
                                // SAFETY: `payload` is the writable slot the caller passes (this function's `# Safety`).
                                unsafe { payload.write(0) };
                                return 0;
                            }
                        };
                        confidence = effect_confidence.min(response.confidence.unwrap_or(1.0));
                        let recorded_from = response.recorded_from.clone();
                        answer = match decode(response.value) {
                            Ok(answer) => answer,
                            Err(reason) => {
                                record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                                let (stop, caught) = refused_reply(&prompt_name, &reason, recorded_from.as_ref());
                                return fail(stop, Some(caught), payload);
                            }
                        };
                        // The upgraded answer carries both answers' tokens.
                        tokens += answer_tokens(response.usage, &answer);
                    }
                    // SAFETY: `answer_facts` is not null (checked above), and the caller
                    // passes it, when not null, as two writable floats (this function's
                    // `# Safety`).
                    unsafe {
                        answer_facts.write(confidence);
                        answer_facts.add(1).write(tokens as f64);
                    }
                }
                // SAFETY: `payload` is the writable slot the caller passes (this function's `# Safety`).
                unsafe { payload.write(answer.bits) };
                record_json_bridge_ns(bridge_start, prompt_wait_before, mock_dispatch_before);
                return 0;
            }
            Err(feedback) => {
                attempt_rendered = crate::prompt_repair_rendered(&rendered, &reply, crate::RefusedBy::Type, &feedback);
                refused = Some((reply, crate::RefusedBy::Type, feedback.clone()));
                last_failure = feedback;
                last_recorded_from = reply_recorded_from.clone();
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
    let (stop, caught) = refused_reply(&prompt_name, &last_failure, last_recorded_from.as_ref());
    fail(stop, Some(caught), payload)
}

/// The stop, and the outage a `try` may take, for a reply `prompt_name`'s
/// type refused for `reason`, as the interpreter says it
/// (`naming_the_recorded_answer`). A reply read from the project's
/// recorded answers (`recorded_from`) is a mistake in the project's own
/// file: the stop names the file and the line to correct, and a fallback
/// that answers in its place says so. A model's reply is the model's
/// mistake, and a fallback takes it without a word.
fn refused_reply(prompt_name: &str, reason: &str, recorded_from: Option<&crate::llm::recorded::RecordedSource>) -> (String, super::outage::Caught) {
    let Some(source) = recorded_from else {
        let unusable = format!("unusable reply: {reason}");
        let caught = super::outage::Caught::new(corvid_ast::FailureKind::Unusable, prompt_name, &unusable);
        return (format!("corvid: {unusable}"), caught);
    };
    let reason = reason.strip_prefix(&format!("prompt `{prompt_name}`: ")).unwrap_or(reason);
    let said = source.refused(prompt_name, reason);
    let unusable = format!("unusable reply: {said}");
    let caught = super::outage::Caught::new(corvid_ast::FailureKind::Unusable, prompt_name, &unusable)
        .said_by_fallback(crate::llm::recorded::fallback_notice(&said));
    (format!("corvid: {unusable}"), caught)
}

/// Charges a call `declared` when its model's price charges nothing for
/// it, every budget open seeing it: the interpreter's rule
/// (`prompt_call_cost`), so a budget stops both tiers at the same call.
/// A price that cannot be read (a catalog error, or a cost past an exact
/// amount) is an error, never taken as unpriced: an embedded library
/// cannot refuse to start, so the call fails with it instead.
pub(super) fn charge_declared_when_unpriced(
    state: &super::state::BridgeState,
    model: &str,
    declared: corvid_decimal::Decimal,
) -> Result<(), crate::RuntimeError> {
    let runtime = state.corvid_runtime();
    let model = if model.is_empty() { runtime.default_model().to_string() } else { model.to_string() };
    // The call was charged its price at its tokens, bounded by bytes when
    // the provider reported none; a model whose price charges nothing for
    // any token is charged its declaration instead.
    let any_token = crate::llm::TokenUsage { prompt_tokens: 1, completion_tokens: 1, ..Default::default() };
    if runtime.model_call_cost(&model, any_token)?.is_zero() {
        crate::observation_handles::record_llm_usage(crate::llm::TokenUsage::default(), declared);
    }
    Ok(())
}

/// The line a prompt's failure prints: the prompt's name, then the reason.
/// A reason that already opens with the prompt's name (a missing recorded
/// answer does) is not named twice.
pub(super) fn prompt_failure(prompt: &str, reason: &dyn std::fmt::Display) -> String {
    let reason = reason.to_string();
    if reason.starts_with(&format!("prompt `{prompt}`")) {
        format!("corvid: {reason}")
    } else {
        format!("corvid: prompt `{prompt}`: {reason}")
    }
}

#[cfg(test)]
mod prompt_failure_tests {
    use super::prompt_failure;

    /// A newcomer who changes the starter's notes reads this line first.
    #[test]
    fn a_reason_that_names_the_prompt_is_not_named_twice() {
        let missing = "prompt `summarize` has no recorded answer for what it asked";
        assert_eq!(prompt_failure("summarize", &missing), format!("corvid: {missing}"));
        assert_eq!(prompt_failure("summarize", &"the model is down"), "corvid: prompt `summarize`: the model is down");
        // Another prompt's name at the start is a different prompt's failure.
        assert_eq!(prompt_failure("summarize", &"prompt `other` failed"), "corvid: prompt `summarize`: prompt `other` failed");
    }
}
