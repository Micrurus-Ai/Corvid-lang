//! A streamed prompt's answer in native code (native streamed prompts
//! NS-2).
//!
//! A native stream is a reference-counted heap object of the C
//! allocator's `corvid_typeinfo_Stream`. Its 8-byte payload holds a
//! pointer to a boxed [`NativeStream`]: the provider's stream, as the
//! runtime's `call_llm_stream` returns it to the interpreter too, and the
//! meter that holds the answer to its prompt's limits
//! (`prompt_stream::PromptStreamMeter`). Compiled code retains, releases
//! and passes the object and never reads it; a `for` loop asks this
//! module for each item. The box is dropped when the allocator frees the
//! object (`corvid_stream_drop_payload`), which drops the provider's
//! stream and so cancels a request whose answer was not read to its end.
//!
//! The stream is pulled: each `next` waits for one chunk on the runtime's
//! handle. There is no producer task and no buffer between the provider
//! and the loop, so the loop is never more than one item behind.
//! (`docs/proposals/native-streamed-prompts.md`)

use std::ffi::c_void;

use futures::StreamExt;

use super::*;
use crate::llm::LlmChunkStream;
use crate::prompt_stream::{PromptStreamLimits, PromptStreamMeter, StreamStop};

extern "C" {
    fn corvid_alloc_typed(payload_bytes: i64, typeinfo: *const c_void) -> *mut u8;
    static corvid_typeinfo_Stream: u8;
}

/// What a native stream object holds.
struct NativeStream {
    /// The prompt whose answer this is, for its failures' messages.
    prompt: String,
    /// The provider's stream, until the answer ends or fails.
    chunks: Option<LlmChunkStream>,
    meter: PromptStreamMeter,
}

/// A new native stream object holding `stream`, with one reference.
fn new_stream_object(stream: NativeStream) -> *mut c_void {
    let boxed = Box::into_raw(Box::new(stream));
    let payload = unsafe { corvid_alloc_typed(8, std::ptr::addr_of!(corvid_typeinfo_Stream).cast()) };
    unsafe { payload.cast::<*mut NativeStream>().write(boxed) };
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
    let slot = payload.cast::<*mut NativeStream>();
    let boxed = unsafe { slot.read() };
    if !boxed.is_null() {
        unsafe { slot.write(std::ptr::null_mut()) };
        drop(unsafe { Box::from_raw(boxed) });
    }
}

/// Opens a `Stream<String>` prompt's answer: the request a whole-answer
/// call makes (`corvid_prompt_call_typed`), sent through the runtime's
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
/// `message_count` Corvid strings, one per role in `message_roles`.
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
) -> *mut c_void {
    let sampling = crate::llm::SamplingParams {
        temperature: (!temperature.is_nan()).then_some(temperature),
        top_p: (!top_p.is_nan()).then_some(top_p),
        max_tokens: u64::try_from(max_tokens).ok(),
    };
    let prompt_name = unsafe { borrow_corvid_string(&prompt_name) }.to_owned();
    let rendered = unsafe { read_corvid_string(rendered) };
    let model = unsafe { read_corvid_string(model) };
    let arg_tags = unsafe { borrow_corvid_string(&arg_types) };
    let llm_args = unsafe { crate::native_trace::decode_trace_values(arg_tags, argc, args_ptr) };
    let conversation = unsafe {
        super::prompt_conversation::conversation_of(&prompt_name, &message_roles, message_count, messages_ptr, history_arg, &llm_args, &rendered)
    };
    let windows = unsafe { super::prompt_conversation::context_windows_of(&prompt_name, &context_windows) };
    let reserve = sampling.max_tokens.unwrap_or(crate::DEFAULT_COMPLETION_TOKEN_ESTIMATE);
    let (rendered, messages) = match super::prompt_conversation::as_sent_to_model(&conversation, &prompt_name, &rendered, windows.get(&model).copied(), reserve) {
        Ok(sent) => sent,
        Err(super::prompt_conversation::ConversationRefusal::InvalidRole(message)) => {
            super::outage::fail(message, None);
            return std::ptr::null_mut();
        }
        Err(super::prompt_conversation::ConversationRefusal::Window(e)) => {
            super::outage::fail_error(format!("corvid: prompt `{prompt_name}`: {e}"), &e, &prompt_name);
            return std::ptr::null_mut();
        }
    };
    let cache_point = match cache_prefix_bytes {
        -2 => Some(crate::llm::CachePoint::AfterSystem),
        bytes => usize::try_from(bytes).ok().map(|bytes| crate::llm::CachePoint::AfterPrefix { bytes }),
    };
    let request = crate::llm::LlmRequest {
        cache_point,
        declared_in: None,
        prompt: prompt_name.clone(),
        model,
        rendered,
        args: llm_args,
        output_schema: None,
        sampling,
        messages,
    };
    let state = bridge();
    let runtime = state.corvid_runtime();
    // Within the deadline of any `try ... timeout` around the call.
    let opened = super::outage::within_deadline(&state.tokio_handle(), async move { runtime.call_llm_stream(request).await });
    match opened {
        Ok(chunks) => new_stream_object(NativeStream {
            prompt: prompt_name,
            chunks: Some(chunks),
            meter: PromptStreamMeter::new(PromptStreamLimits {
                max_tokens: u64::try_from(prompt_max_tokens).ok(),
                min_confidence: (!min_confidence.is_nan()).then_some(min_confidence),
                effect_confidence,
                // A loop over the stream charges no declared cost, as on
                // the interpreter, where only a streaming agent's `yield`
                // carries a chunk's cost on.
                cost: corvid_decimal::Decimal::ZERO,
            }),
        }),
        Err(e) => {
            panic_if_replay_runtime_error(&format!("corvid prompt `{prompt_name}` replay failed"), &e);
            super::outage::fail_error(format!("corvid: prompt `{prompt_name}`: {e}"), &e, &prompt_name);
            std::ptr::null_mut()
        }
    }
}

/// The stream's next item, for a `for` loop: 1 with a new string the
/// loop owns written to `item`, or 0 when the answer has ended.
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
    unsafe { item.write(0) };
    if stream.is_null() {
        return 0;
    }
    let boxed = unsafe { stream.cast::<*mut NativeStream>().read() };
    if boxed.is_null() {
        return 0;
    }
    // SAFETY: native code runs one thread of control at a time, and the
    // object stays alive while its loop holds a reference.
    let native = unsafe { &mut *boxed };
    let state = bridge();
    loop {
        let Some(chunks) = native.chunks.as_mut() else { return 0 };
        // Within the deadline of any `try ... timeout` around the loop.
        let next = super::outage::within_deadline(&state.tokio_handle(), async { Ok(chunks.next().await) });
        let chunk = match next {
            Ok(Some(Ok(chunk))) => chunk,
            Ok(None) => {
                native.chunks = None;
                return 0;
            }
            Ok(Some(Err(e))) | Err(e) => {
                native.chunks = None;
                panic_if_replay_runtime_error(&format!("corvid prompt `{}` replay failed", native.prompt), &e);
                super::outage::fail_error(format!("corvid: prompt `{}`: {e}", native.prompt), &e, &native.prompt);
                return 1;
            }
        };
        match native.meter.take(chunk) {
            Ok(None) => continue,
            Ok(Some(metered)) => {
                if metered.done {
                    native.chunks = None;
                }
                let text = string_from_rust(metered.text);
                unsafe { item.write(std::mem::transmute::<CorvidString, *const u8>(text) as i64) };
                return 1;
            }
            Err(stop) => {
                native.chunks = None;
                // The interpreter's words for the same failure.
                let reason = match stop {
                    StreamStop::TokenLimit { limit, used } => format!("stream token limit exceeded: used {used} over limit {limit}"),
                    StreamStop::ConfidenceFloor { floor, actual } => {
                        format!("stream confidence floor breached: actual {actual:.3} below required {floor:.3}")
                    }
                };
                super::outage::fail(format!("corvid: prompt `{}`: {reason}", native.prompt), None);
                return 1;
            }
        }
    }
}
