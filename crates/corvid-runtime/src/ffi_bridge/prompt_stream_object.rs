//! A streamed prompt's answer in native code.
//!
//! A native stream is a reference-counted heap object of the C
//! allocator's `corvid_typeinfo_Stream`. Its 8-byte payload holds a
//! pointer to a boxed [`StreamObject`]: its turn, and a [`NativeStream`],
//! the provider's stream, as the
//! runtime's `call_llm_stream` returns it to the interpreter too, and the
//! meter that holds the answer to its prompt's limits and, for a stream
//! of typed items, reads each item out of it (`prompt_stream`). Compiled
//! code retains, releases and passes the object and never reads it; a
//! `for` loop asks this module for each item. The box is dropped when the
//! allocator frees the object (`corvid_stream_drop_payload`), which drops
//! the provider's stream and so cancels a request whose answer was not
//! read to its end.
//!
//! The stream is pulled: each `next` waits for the chunks one item needs
//! on the runtime's handle. There is no producer task and no buffer
//! between the provider and the loop, so the loop is never more than one
//! chunk behind. (`docs/proposals/native-streamed-prompts.md`)

#![deny(clippy::undocumented_unsafe_blocks)]

use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::Arc;

use futures::StreamExt;

use super::*;
use crate::llm::LlmChunkStream;
use crate::prompt_stream::{ItemStreamStop, PromptItemMeter, PromptStreamLimits, PromptStreamMeter, StreamStop, StreamedItem};

extern "C" {
    fn corvid_alloc_typed(payload_bytes: i64, typeinfo: *const c_void) -> *mut u8;
    fn corvid_release(payload: *const u8);
    fn corvid_retain(payload: *const u8);
    fn corvid_list_slots(payload: u64) -> *const u64;
    static corvid_typeinfo_Stream: u8;
}

/// How a stream's answer becomes the items its loop reads.
enum Reading {
    /// A `Stream<String>`: each chunk's text is an item.
    Text(PromptStreamMeter),
    /// A stream of typed items: the answer is `{"items": [...]}`, and each
    /// item is decoded through the plan the compiler embedded, as a
    /// whole-answer call's reply is.
    Items {
        meter: PromptItemMeter,
        /// Items a chunk completed that the loop has not asked for yet.
        ready: VecDeque<StreamedItem>,
        /// Whether the answer's last chunk has arrived.
        ended: bool,
        plan: *const u8,
        plan_len: i64,
        typeinfos: *const *const c_void,
    },
    /// An answer the prompt call already has whole: a streamed
    /// prompt with a clause that needs its whole answer is delivered as a
    /// stream of one item, or of the limit that answer broke.
    Whole {
        /// The answer, owned by the stream until its loop reads it.
        item: Option<i64>,
        stop: Option<StreamStop>,
    },
    /// The items of a typed stream answered whole: the list the
    /// prompt call decoded, read one item at a time.
    WholeItems {
        /// The list, owned by the stream.
        list: i64,
        /// The next item to hand over.
        next: usize,
        /// Whether an item is a counted heap value, which the loop is
        /// given its own reference to.
        counted: bool,
        stop: Option<StreamStop>,
    },
    /// A streaming agent's stream: its body, run as the loop asks
    /// for items.
    Generator(super::generator_stream::GeneratorStream),
}

impl Drop for NativeStream {
    fn drop(&mut self) {
        // An answer no loop read is the stream's to release.
        match self.reading {
            // SAFETY: a `Whole` item still held, or a `WholeItems` list, is a
            // counted heap value the stream took ownership of when it was made
            // (`corvid_stream_of_answer`, `corvid_stream_of_items`,
            // `stream_of_list`); a `Whole` item a loop read was taken out, so
            // this releases only the stream's own reference, once, as the
            // stream is dropped.
            Reading::Whole { item: Some(bits), .. } | Reading::WholeItems { list: bits, .. } if bits != 0 => unsafe { corvid_release(bits as *const u8) },
            _ => {}
        }
    }
}

/// What a native stream object's payload points to: the stream, and whose
/// turn it is to read it.
///
/// Reading an item can wait (for a chunk, or for a streaming agent's body),
/// and a parallel arm that waits lets the other arms run. Two arms can hold
/// one stream: a `parallel:` block's arms, or a `parallel for`'s items, are
/// given the same object. So a read takes the stream's turn before it
/// touches the stream, and an arm that finds the turn taken waits for it,
/// as a second reader waits on the interpreter (`StreamValue::next_chunk`'s
/// lock). Each reader gets the next item, and no item is given twice.
struct StreamObject {
    /// Held by the read under way, from before the stream is touched until
    /// the read returns, on every way out.
    turn: Arc<tokio::sync::Mutex<()>>,
    /// Touched only by the read that holds `turn`.
    stream: UnsafeCell<NativeStream>,
}

/// What a native stream object holds.
struct NativeStream {
    /// The prompt whose answer this is, for its failures' messages.
    prompt: String,
    /// The provider's stream, until the answer ends or fails.
    chunks: Option<LlmChunkStream>,
    reading: Reading,
    /// Whether the stream has ended or failed; it then yields nothing more.
    over: bool,
}

/// Releases an item a stream handed out that no reader will take.
///
/// # Safety
/// `item` must be a counted heap value the caller owns.
pub(super) unsafe fn release_item(item: i64) {
    // SAFETY: `item` is a counted heap value the caller owns, as this
    // function's `# Safety` requires, so giving up that one reference is the
    // caller's to do.
    unsafe { corvid_release(item as *const u8) };
}

/// A new stream of the items of `list`, a native list it takes, read one
/// at a time as a typed stream answered whole is. `counted` says an item
/// is a counted heap value.
///
/// Although this function is safe to call, the stream it makes reads and
/// finally releases `list`, so `list` must be a live native list whose
/// reference the caller hands over; both callers in `stream_fan_out` pass a
/// list `list_of` has just built.
pub(super) fn stream_of_list(list: i64, counted: bool) -> *mut c_void {
    new_stream_object(NativeStream {
        prompt: String::new(),
        chunks: None,
        reading: Reading::WholeItems { list, next: 0, counted, stop: None },
        over: false,
    })
}

/// A new native stream object holding `stream`, with one reference.
fn new_stream_object(stream: NativeStream) -> *mut c_void {
    let boxed = Box::into_raw(Box::new(StreamObject { turn: Arc::new(tokio::sync::Mutex::new(())), stream: UnsafeCell::new(stream) }));
    // SAFETY: `corvid_typeinfo_Stream` is the C allocator's static type info
    // for a stream, alive for the whole program, and 8 is the payload size it
    // declares; the allocator ends the program rather than return null.
    let payload = unsafe { corvid_alloc_typed(8, std::ptr::addr_of!(corvid_typeinfo_Stream).cast()) };
    // SAFETY: `payload` is a fresh, non-null, 8-byte allocation, aligned for a
    // pointer like every payload the allocator hands out, and nothing else
    // refers to it yet.
    unsafe { payload.cast::<*mut StreamObject>().write(boxed) };
    payload.cast()
}

/// Drops the boxed stream of an object the allocator is freeing.
///
/// # Safety
/// Called once per object, by the allocator, with the object's payload.
#[no_mangle]
pub unsafe extern "C" fn corvid_stream_drop_payload(payload: *mut c_void) {
    if payload.is_null() {
        return;
    }
    let slot = payload.cast::<*mut StreamObject>();
    // SAFETY: `payload` is a non-null stream object's payload, as this
    // function's `# Safety` requires; its 8 bytes hold the box pointer
    // `new_stream_object` wrote, or null after an earlier drop.
    let boxed = unsafe { slot.read() };
    if !boxed.is_null() {
        // SAFETY: the same live payload slot; nulling it first makes a second
        // call for the same object a no-op instead of a double free.
        unsafe { slot.write(std::ptr::null_mut()) };
        // SAFETY: `boxed` came from `Box::into_raw` in `new_stream_object`
        // and, its slot now null, is reclaimed here exactly once.
        drop(unsafe { Box::from_raw(boxed) });
    }
}

/// Opens a streamed prompt's answer: the request a whole-answer call
/// makes (`corvid_prompt_call_typed`), sent through the runtime's
/// streaming call, which checks prices and budgets, records the call, and
/// replays a recorded answer at its recorded chunk boundaries. The answer
/// is read with [`corvid_stream_next`].
///
/// A request that cannot be sent is a failure of this call, as on the
/// interpreter: an outage is held for a `try` that catches it, and the
/// stream is then null, which nothing reads.
///
/// # Safety
/// The strings must be live Corvid strings; `args_ptr` holds `argc`
/// trace slots tagged by `arg_types`; `messages_ptr` holds
/// `message_count` Corvid strings, one per role in `message_roles`;
/// `plan`, `plan_len` and `typeinfos` as for `corvid_json_decode_typed`,
/// for the stream's item type, and alive as long as the program;
/// `image_params` a live Corvid string.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn corvid_prompt_stream_open(
    prompt_name: CorvidString,
    rendered: CorvidString,
    model: CorvidString,
    arg_types: CorvidString,
    argc: i64,
    args_ptr: i64,
    // The prompt's resolved sampling: NaN, or a negative token count, is
    // the adapter's default.
    temperature: f64,
    top_p: f64,
    max_tokens: i64,
    // The prompt's own `max_tokens` (-1 when unset), which the answer's
    // tokens so far may not pass.
    prompt_max_tokens: i64,
    // `with min_confidence X` (NaN when unset): no piece's confidence may
    // fall below it. And the prompt's declared confidence, a piece's own
    // when the model reports none.
    min_confidence: f64,
    effect_confidence: f64,
    // `with provider_cache`: how many bytes of the rendered prompt are its
    // fixed text; -1 for none, -2 for after its system messages.
    cache_prefix_bytes: i64,
    // The prompt's role messages, its history argument (-1 for none) and
    // the context window each declared model states, as for
    // `corvid_prompt_call_typed`.
    message_roles: CorvidString,
    message_count: i64,
    messages_ptr: i64,
    history_arg: i64,
    context_windows: CorvidString,
    // A stream of typed items: the schema the model is asked for, which
    // lists the items (empty for a stream of text), and the plan that
    // decodes one item.
    schema_json: CorvidString,
    // The name of the type the stream's answer is read as; empty for a
    // stream of text.
    reply_type: CorvidString,
    plan: *const u8,
    plan_len: i64,
    typeinfos: *const *const c_void,
    // The prompt's image parameters, as for `corvid_prompt_call_typed`.
    image_params: CorvidString,
) -> *mut c_void {
    // A failure already held in this statement (an argument outside its
    // refinement, in a library) means the model is never asked.
    if super::outage::library_stop_held() {
        return std::ptr::null_mut();
    }
    // A run its person cancelled, or an arm its group cancelled, asks the
    // model nothing more, as on the interpreter.
    // SAFETY: `prompt_name` is a live Corvid string, as this function's
    // `# Safety` requires, and is borrowed only for this call.
    if !super::before_model_call(unsafe { borrow_corvid_string(&prompt_name) }) {
        return std::ptr::null_mut();
    }
    let sampling = crate::llm::SamplingParams {
        temperature: (!temperature.is_nan()).then_some(temperature),
        top_p: (!top_p.is_nan()).then_some(top_p),
        max_tokens: u64::try_from(max_tokens).ok(),
    };
    // SAFETY: `prompt_name` is a live Corvid string, as this function's
    // `# Safety` requires; the borrow is copied before it ends.
    let prompt_name = unsafe { borrow_corvid_string(&prompt_name) }.to_owned();
    // SAFETY: `rendered` is a live Corvid string, as this function's
    // `# Safety` requires; `read_corvid_string` copies its bytes and leaves
    // the caller's reference alone.
    let rendered = unsafe { read_corvid_string(rendered) };
    // SAFETY: `model` is a live Corvid string, as this function's `# Safety`
    // requires; it is copied, and the caller's reference left alone.
    let model = unsafe { read_corvid_string(model) };
    // SAFETY: `arg_types` is a live Corvid string, as this function's
    // `# Safety` requires, and the caller keeps it alive for this call.
    let arg_tags = unsafe { borrow_corvid_string(&arg_types) };
    // SAFETY: `args_ptr` holds `argc` trace slots tagged by `arg_tags`, as
    // this function's `# Safety` requires; they are only read.
    let llm_args = unsafe { crate::native_trace::decode_trace_values(arg_tags, argc, args_ptr) };
    // SAFETY: `schema_json` is a live Corvid string, as this function's
    // `# Safety` requires; it is copied, and the caller's reference left
    // alone.
    let schema_text = unsafe { read_corvid_string(schema_json) };
    let schema: Option<serde_json::Value> = (!schema_text.is_empty()).then(|| {
        serde_json::from_str(&schema_text)
            .unwrap_or_else(|err| panic!("internal compiler error: prompt `{prompt_name}` schema is not JSON: {err}"))
    });
    // SAFETY: `reply_type` is a live Corvid string, as this function's
    // `# Safety` requires; it is copied, and the caller's reference left
    // alone.
    let reply_type = unsafe { read_corvid_string(reply_type) };
    // The images go on the conversation's last user message, read and
    // checked as the whole-answer call reads them.
    // SAFETY: `image_params` is a live Corvid string, as this function's
    // `# Safety` requires, which is all `images_of` asks.
    let images = match unsafe { super::prompt_conversation::images_of(&prompt_name, &image_params, &llm_args) } {
        Ok(images) => images,
        Err(message) => {
            super::outage::fail(message, None);
            return std::ptr::null_mut();
        }
    };
    // SAFETY: `message_roles` is a live Corvid string holding the roles, and
    // `messages_ptr` holds `message_count` Corvid strings, one per role, as
    // this function's `# Safety` requires and `conversation_of` asks.
    let conversation = unsafe {
        super::prompt_conversation::conversation_of(&prompt_name, &message_roles, message_count, messages_ptr, history_arg, &llm_args, &rendered, images)
    };
    // SAFETY: `context_windows` is a live Corvid string, as this function's
    // `# Safety` requires, which is all `context_windows_of` asks.
    let windows = unsafe { super::prompt_conversation::context_windows_of(&prompt_name, &context_windows) };
    let reserve = sampling.max_tokens.unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
    let (rendered, messages) = match super::prompt_conversation::as_sent_to_model(&conversation, &prompt_name, &rendered, windows.get(bridge().corvid_runtime().answering_model(&model)).copied(), reserve) {
        Ok(sent) => sent,
        Err(super::prompt_conversation::ConversationRefusal::InvalidRole(message)) => {
            super::outage::fail(message, None);
            return std::ptr::null_mut();
        }
        Err(super::prompt_conversation::ConversationRefusal::Window(e)) => {
            super::outage::fail_error(super::prompt_exports::prompt_failure(&prompt_name, &e), &e, &prompt_name);
            return std::ptr::null_mut();
        }
    };
    let cache_point = match cache_prefix_bytes {
        -2 => Some(crate::llm::CachePoint::AfterSystem),
        bytes => usize::try_from(bytes).ok().map(|bytes| crate::llm::CachePoint::AfterPrefix { bytes }),
    };
    let streams_items = schema.is_some();
    let request = crate::llm::LlmRequest {
        output_type: (!reply_type.is_empty()).then_some(reply_type),
        cache_point,
        declared_in: None,
        prompt: prompt_name.clone(),
        model,
        rendered,
        args: llm_args,
        output_schema: schema,
        sampling,
        messages,
    };
    let state = bridge();
    let runtime = state.corvid_runtime();
    // Within the deadline of any `try ... timeout` around the call.
    let opened = super::outage::within_deadline(&state.tokio_handle(), async move { runtime.call_llm_stream(request).await });
    let chunks = match opened {
        Ok(chunks) => chunks,
        Err(e) => {
            stop_if_replay_failed(&format!("corvid prompt `{prompt_name}` replay failed"), &e);
            super::outage::fail_error(super::prompt_exports::prompt_failure(&prompt_name, &e), &e, &prompt_name);
            return std::ptr::null_mut();
        }
    };
    let limits = PromptStreamLimits {
        max_tokens: u64::try_from(prompt_max_tokens).ok(),
        min_confidence: (!min_confidence.is_nan()).then_some(min_confidence),
        effect_confidence,
        // A loop over the stream charges no declared cost, as on the
        // interpreter, where only a streaming agent's `yield` carries a
        // chunk's cost on.
        cost: corvid_decimal::Decimal::ZERO,
    };
    let reading = if streams_items {
        Reading::Items { meter: PromptItemMeter::new(limits), ready: VecDeque::new(), ended: false, plan, plan_len, typeinfos }
    } else {
        Reading::Text(PromptStreamMeter::new(limits))
    };
    new_stream_object(NativeStream { prompt: prompt_name, chunks: Some(chunks), reading, over: false })
}

/// A stream of an answer the prompt call already has whole: a
/// streamed prompt with a `route`, a `rollout` or `progressive` stages is
/// answered by `corvid_prompt_call_typed`, with every clause applied, and
/// delivered as a stream of one item, as on the interpreter. The answer
/// is held to the prompt's `max_tokens` and `min_confidence` first: one
/// that breaks a limit fails the stream at its first item.
///
/// A null `answer` is a call that failed and is unwinding; its stream is
/// null too, which nothing reads.
///
/// # Safety
/// `prompt_name` must be a live Corvid string, and `answer` an owned
/// Corvid string, which the stream takes, or null.
#[no_mangle]
pub unsafe extern "C" fn corvid_stream_of_answer(
    prompt_name: CorvidString,
    answer: i64,
    confidence: f64,
    tokens: f64,
    prompt_max_tokens: i64,
    min_confidence: f64,
) -> *mut c_void {
    if answer == 0 {
        return std::ptr::null_mut();
    }
    let tokens = tokens.max(0.0) as u64;
    let stop = match (u64::try_from(prompt_max_tokens).ok(), (!min_confidence.is_nan()).then_some(min_confidence)) {
        (Some(limit), _) if tokens > limit => Some(StreamStop::TokenLimit { limit, used: tokens }),
        (_, Some(floor)) if confidence < floor => Some(StreamStop::ConfidenceFloor { floor, actual: confidence }),
        _ => None,
    };
    new_stream_object(NativeStream {
        // SAFETY: `prompt_name` is a live Corvid string, as this function's
        // `# Safety` requires; the borrow is copied before it ends.
        prompt: unsafe { borrow_corvid_string(&prompt_name) }.to_owned(),
        chunks: None,
        reading: Reading::Whole { item: Some(answer), stop },
        over: false,
    })
}

/// A stream of the items of a typed stream answered whole: the
/// list `corvid_prompt_call_typed` decoded from `{"items": [...]}`, held
/// to the prompt's limits first, then read one item at a time. `counted`
/// says an item is a counted heap value.
///
/// # Safety
/// `prompt_name` must be a live Corvid string, and `list` an owned native
/// list, which the stream takes, or null for a call that failed.
#[no_mangle]
pub unsafe extern "C" fn corvid_stream_of_items(
    prompt_name: CorvidString,
    list: i64,
    counted: i64,
    confidence: f64,
    tokens: f64,
    prompt_max_tokens: i64,
    min_confidence: f64,
) -> *mut c_void {
    if list == 0 {
        return std::ptr::null_mut();
    }
    let tokens = tokens.max(0.0) as u64;
    let stop = match (u64::try_from(prompt_max_tokens).ok(), (!min_confidence.is_nan()).then_some(min_confidence)) {
        (Some(limit), _) if tokens > limit => Some(StreamStop::TokenLimit { limit, used: tokens }),
        (_, Some(floor)) if confidence < floor => Some(StreamStop::ConfidenceFloor { floor, actual: confidence }),
        _ => None,
    };
    new_stream_object(NativeStream {
        // SAFETY: `prompt_name` is a live Corvid string, as this function's
        // `# Safety` requires; the borrow is copied before it ends.
        prompt: unsafe { borrow_corvid_string(&prompt_name) }.to_owned(),
        chunks: None,
        reading: Reading::WholeItems { list, next: 0, counted: counted != 0, stop },
        over: false,
    })
}

/// The interpreter's words for a stream that broke one of its limits.
fn limit_reason(stop: StreamStop) -> String {
    match stop {
        StreamStop::TokenLimit { limit, used } => format!("stream token limit exceeded: used {used} over limit {limit}"),
        StreamStop::ConfidenceFloor { floor, actual } => {
            format!("stream confidence floor breached: actual {actual:.3} below required {floor:.3}")
        }
    }
}

/// A stream failed; the failure is already raised.
pub(super) struct Failed;

impl NativeStream {
    /// Fail the stream for `stop`: a broken limit stops the program, and
    /// an answer that is not the items asked for is an unusable reply,
    /// which a `try` takes, as on the interpreter.
    fn stop(&mut self, stop: ItemStreamStop) -> Failed {
        self.over = true;
        self.chunks = None;
        match stop {
            ItemStreamStop::Limit(limit) => {
                let typed = match &limit {
                    StreamStop::TokenLimit { limit, .. } => crate::public_failure_text::TypedStop::TokenLimit { limit: *limit },
                    StreamStop::ConfidenceFloor { floor, .. } => crate::public_failure_text::TypedStop::ConfidenceFloor { floor: *floor },
                };
                super::outage::fail_typed(format!("corvid: prompt `{}`: {}", self.prompt, limit_reason(limit)), typed)
            }
            ItemStreamStop::Unusable(problem) => {
                let unusable = format!("unusable reply: prompt `{}`: {problem}", self.prompt);
                let caught = super::outage::Caught::new(corvid_ast::FailureKind::Unusable, self.prompt.as_str(), &unusable);
                super::outage::fail(format!("corvid: {unusable}"), Some(caught));
            }
        }
        Failed
    }

    /// The next chunk the provider sends, or `None` when its stream has
    /// ended.
    fn next_chunk(&mut self, state: &BridgeState) -> Result<Option<crate::llm::LlmStreamChunk>, Failed> {
        let Some(chunks) = self.chunks.as_mut() else { return Ok(None) };
        // Within the deadline of any `try ... timeout` around the loop.
        match super::outage::within_deadline(&state.tokio_handle(), async { Ok(chunks.next().await) }) {
            Ok(Some(Ok(chunk))) => Ok(Some(chunk)),
            Ok(None) => {
                self.chunks = None;
                Ok(None)
            }
            Ok(Some(Err(e))) | Err(e) => {
                self.over = true;
                self.chunks = None;
                stop_if_replay_failed(&format!("corvid prompt `{}` replay failed", self.prompt), &e);
                super::outage::fail_error(super::prompt_exports::prompt_failure(&self.prompt, &e), &e, &self.prompt);
                Err(Failed)
            }
        }
    }

    /// The stream's next item as the bits compiled code holds, or `None`
    /// at its end.
    fn next_item(&mut self, state: &BridgeState) -> Result<Option<i64>, Failed> {
        loop {
            if self.over {
                return Ok(None);
            }
            if let Reading::Generator(generator) = &mut self.reading {
                return match generator.next() {
                    super::generator_stream::Step::Item(item) => Ok(Some(item)),
                    super::generator_stream::Step::Ended => {
                        self.over = true;
                        Ok(None)
                    }
                    super::generator_stream::Step::Failed => {
                        self.over = true;
                        Err(Failed)
                    }
                };
            }
            if let Reading::Whole { item, stop } = &mut self.reading {
                if let Some(stop) = stop.take() {
                    return Err(self.stop(ItemStreamStop::Limit(stop)));
                }
                self.over = true;
                return Ok(item.take());
            }
            if let Reading::WholeItems { list, next, counted, stop } = &mut self.reading {
                if let Some(stop) = stop.take() {
                    return Err(self.stop(ItemStreamStop::Limit(stop)));
                }
                // SAFETY: `list` is a live native list this stream owns: the
                // `# Safety` of `corvid_stream_of_items` requires it, and
                // `stream_of_list`, though a safe function, relies on its
                // callers for it. Both list layouts begin with their length.
                let length = unsafe { *(*list as *const i64) }.max(0) as usize;
                if *next >= length {
                    self.over = true;
                    return Ok(None);
                }
                // SAFETY: the same live list; `next` is below its length, so
                // the slot read is one of its items.
                let bits = unsafe { *corvid_list_slots(*list as u64).add(*next) } as i64;
                *next += 1;
                if *counted && bits != 0 {
                    // SAFETY: `counted` says each item is a counted heap value,
                    // and the list still holds this one, so it is alive; the
                    // loop is given a reference of its own.
                    unsafe { corvid_retain(bits as *const u8) };
                }
                return Ok(Some(bits));
            }
            if let Reading::Items { meter, ready, ended, plan, plan_len, typeinfos } = &mut self.reading {
                // An item an earlier chunk completed is decoded when the
                // loop asks for it, so a malformed one fails after the
                // items before it were read.
                if let Some(item) = ready.pop_front() {
                    // SAFETY: `plan`, `plan_len` and `typeinfos` are the decode
                    // plan for the stream's item type that the compiler
                    // embedded, alive as long as the program, as the
                    // `# Safety` of `corvid_prompt_stream_open`, which stored
                    // them, requires.
                    let decoded = unsafe { crate::ffi_bridge::typed_json::native_answer_from_model_reply(item.json.clone(), *plan, *plan_len, *typeinfos) };
                    return match decoded {
                        Ok(answer) => Ok(Some(answer.bits)),
                        Err(problem) => Err(self.stop(PromptItemMeter::malformed(&item, &problem))),
                    };
                }
                // Every item is read: was the answer whole?
                if *ended {
                    return match meter.finish() {
                        Ok(()) => {
                            self.chunks = None;
                            self.over = true;
                            Ok(None)
                        }
                        Err(stop) => Err(self.stop(stop)),
                    };
                }
            }
            let Some(chunk) = self.next_chunk(state)? else {
                return match &self.reading {
                    Reading::Text(_) | Reading::Whole { .. } | Reading::WholeItems { .. } | Reading::Generator(_) => Ok(None),
                    // A list of items that never closed.
                    Reading::Items { .. } => Err(self.stop(PromptItemMeter::ended_early())),
                };
            };
            match &mut self.reading {
                Reading::Text(meter) => match meter.take(chunk) {
                    Ok(None) => continue,
                    Ok(Some(metered)) => {
                        if metered.done {
                            self.chunks = None;
                        }
                        let text = string_from_rust(metered.text);
                        // SAFETY: `CorvidString` is `#[repr(transparent)]` over
                        // its descriptor pointer, so it has the layout of
                        // `*const u8`; the new string's one reference passes to
                        // the loop.
                        return Ok(Some(unsafe { std::mem::transmute::<CorvidString, *const u8>(text) } as i64));
                    }
                    Err(stop) => return Err(self.stop(ItemStreamStop::Limit(stop))),
                },
                Reading::Items { meter, ready, ended, .. } => match meter.take(&chunk) {
                    Ok(items) => {
                        ready.extend(items);
                        *ended = chunk.done;
                    }
                    Err(stop) => return Err(self.stop(stop)),
                },
                Reading::Whole { .. } | Reading::WholeItems { .. } | Reading::Generator(_) => {
                    unreachable!("an answer held whole, or a streaming agent's stream, reads no chunks")
                }
            }
        }
    }
}

/// The stream's next item, for a `for` loop: 1 with the item written to
/// `item` (a new value the loop owns, or a scalar's bits), or 0 when the
/// answer has ended.
///
/// A stream that fails, or breaks one of its prompt's limits, fails here,
/// at the item where the interpreter raises the same failure inside the
/// loop. An outage is held for a `try` that catches it; this then answers
/// 1 with an empty slot, and the test compiled code makes before the
/// loop's body unwinds before anything reads it.
///
/// # Safety
/// `stream` must be a live native stream object or null; `item` a
/// writable slot.
#[no_mangle]
pub unsafe extern "C" fn corvid_stream_next(stream: *mut c_void, item: *mut i64) -> i64 {
    // SAFETY: `stream` is a live native stream object or null, and `item` a
    // writable slot, as this function's `# Safety` requires, which is what
    // `stream_next_checked` asks.
    match unsafe { stream_next_checked(stream, item) } {
        Ok(true) | Err(Failed) => 1,
        Ok(false) => 0,
    }
}

/// The stream's next item, written to `item`: `Ok(true)` with an item
/// (a new value the caller owns, or a scalar's bits), `Ok(false)` at the
/// end, and `Err` when the stream failed, its failure held. A `for` loop
/// and a fan-out (`stream_fan_out`) read a stream through this.
///
/// # Safety
/// As [`corvid_stream_next`]'s.
pub(super) unsafe fn stream_next_checked(stream: *mut c_void, item: *mut i64) -> Result<bool, Failed> {
    // SAFETY: `item` is a writable slot, as this function's `# Safety`
    // requires.
    unsafe { item.write(0) };
    if stream.is_null() {
        return Ok(false);
    }
    // SAFETY: `stream` is a live native stream object, as this function's
    // `# Safety` requires; its payload holds the box pointer
    // `new_stream_object` wrote, or null once dropped.
    let boxed = unsafe { stream.cast::<*mut StreamObject>().read() };
    if boxed.is_null() {
        return Ok(false);
    }
    // SAFETY: the object stays alive while its reader holds a reference,
    // and only `stream`, behind its `UnsafeCell`, is ever borrowed mutably.
    let object = unsafe { &*boxed };
    let _turn = take_turn(object)?;
    // SAFETY: this read holds the stream's turn until it returns, so no
    // other reference to the stream exists meanwhile.
    let native = unsafe { &mut *object.stream.get() };
    match native.next_item(bridge())? {
        Some(bits) => {
            // SAFETY: `item` is the same writable slot.
            unsafe { item.write(bits) };
            Ok(true)
        }
        None => Ok(false),
    }
}

/// What a reader of a stream may do now.
enum Turn {
    /// The turn was free and is this reader's until the guard drops.
    Ours(tokio::sync::OwnedMutexGuard<()>),
    /// Another parallel arm holds it while it waits for an item: this arm
    /// waits its turn, and the others run meanwhile.
    WaitOnThisArm,
    /// It is held and this reader is not on an arm, so nothing can run to
    /// give it back.
    NothingCanGiveItBack,
}

/// What `turn` lets a reader do now, `on_an_arm` or not.
fn turn_now(turn: &Arc<tokio::sync::Mutex<()>>, on_an_arm: bool) -> Turn {
    match turn.clone().try_lock_owned() {
        Ok(ours) => Turn::Ours(ours),
        Err(_) if on_an_arm => Turn::WaitOnThisArm,
        Err(_) => Turn::NothingCanGiveItBack,
    }
}

/// What a program is told when it reads a stream while that stream is
/// already being read and nothing can finish the first read.
const READ_IN_TWO_PLACES: &str =
    "corvid: a stream was read while it was already being read, and nothing could finish that read first; read a stream in one place at a time";

/// The stream's turn to be read, held until the guard is dropped. A read
/// on another parallel arm that holds it is waited for, as an arm waits
/// for anything else, within the reader's own `try ... timeout`: a reader
/// whose deadline passes while it waits has timed out, an outage its `try`
/// catches, and never reads the stream. Held where no arm can give it
/// back, the program stops saying so; inside a library's call the stop is
/// held and handed back as the call's failure.
fn take_turn(object: &StreamObject) -> Result<tokio::sync::OwnedMutexGuard<()>, Failed> {
    match turn_now(&object.turn, super::on_an_arm()) {
        Turn::Ours(ours) => Ok(ours),
        Turn::WaitOnThisArm => {
            let turn = object.turn.clone();
            match super::outage::within_deadline(&bridge().tokio_handle(), async move { Ok(turn.lock_owned().await) }) {
                Ok(ours) => Ok(ours),
                Err(error) => {
                    super::outage::fail_error(format!("corvid: {error}"), &error, "stream");
                    Err(Failed)
                }
            }
        }
        Turn::NothingCanGiveItBack => {
            super::outage::fail_stop(READ_IN_TWO_PLACES.to_string(), super::outage::LibraryStop::Error);
            Err(Failed)
        }
    }
}

#[cfg(test)]
mod turn_tests {
    use super::*;

    #[test]
    fn a_free_turn_is_taken_at_once_on_an_arm_or_not() {
        let turn = Arc::new(tokio::sync::Mutex::new(()));
        assert!(matches!(turn_now(&turn, false), Turn::Ours(_)));
        assert!(matches!(turn_now(&turn, true), Turn::Ours(_)));
    }

    #[test]
    fn a_held_turn_is_waited_for_only_on_an_arm() {
        let turn = Arc::new(tokio::sync::Mutex::new(()));
        let _first = turn.clone().try_lock_owned().expect("free");
        assert!(matches!(turn_now(&turn, true), Turn::WaitOnThisArm));
        assert!(matches!(turn_now(&turn, false), Turn::NothingCanGiveItBack));
    }

    #[test]
    fn a_turn_is_free_again_when_its_read_ends() {
        let turn = Arc::new(tokio::sync::Mutex::new(()));
        drop(turn.clone().try_lock_owned().expect("free"));
        assert!(matches!(turn_now(&turn, false), Turn::Ours(_)));
    }

    #[test]
    fn reading_in_two_places_is_told_in_plain_words() {
        assert!(READ_IN_TWO_PLACES.starts_with("corvid: a stream was read while it was already being read"));
        assert!(READ_IN_TWO_PLACES.ends_with("read a stream in one place at a time"));
    }
}

/// A streaming agent's compiled entry: runs the agent's body with the
/// arguments in `args`, which it takes ownership of.
#[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
pub type StreamingAgentEntry = unsafe extern "C" fn(args: *const i64);

/// Opens a streaming agent's stream: a new
/// stream object whose body, `entry` with the call's `argc` arguments, runs
/// as its loop asks for items, yielding each through `corvid_stream_yield`.
/// Nothing runs before the first item is asked for. `counted` says whether
/// an item is a counted heap value.
///
/// # Safety
/// `args` holds `argc` argument slots, whose owned references pass to the
/// stream; `entry` is the agent's compiled entry.
// Not built where the coroutine it starts has no backend; native code is
// refused by name there, so nothing calls it.
#[cfg(not(any(all(windows, target_arch = "aarch64"), target_family = "wasm")))]
#[no_mangle]
pub unsafe extern "C" fn corvid_stream_generate(entry: StreamingAgentEntry, args: *const i64, argc: i64, counted: i64) -> *mut c_void {
    // SAFETY: `args` holds `argc` argument slots, as this function's
    // `# Safety` requires, and `argc` is positive here; they are copied out
    // before the call returns.
    let args: Vec<i64> = if argc > 0 { unsafe { std::slice::from_raw_parts(args, argc as usize) }.to_vec() } else { Vec::new() };
    // SAFETY: `entry` is the agent's compiled entry, as this function's
    // `# Safety` requires, and the closure owns the copied slots, so the
    // pointer it passes stays valid while the body runs; the slots' owned
    // references pass to the body.
    let body = move || unsafe { entry(args.as_ptr()) };
    let generator = super::generator_stream::GeneratorStream::new(bridge().tokio_handle(), counted != 0, body);
    new_stream_object(NativeStream { prompt: String::new(), chunks: None, reading: Reading::Generator(generator), over: false })
}
