//! The conversation a native prompt call sends: its role messages, the
//! history an argument holds, and the turn, as compiled code passes them,
//! and that conversation as one model is sent it. A whole-answer call
//! (`corvid_prompt_call_typed`) and a streamed one
//! (`corvid_prompt_stream_open`) both build theirs here, and read the
//! images it carries here, so the two send the same conversation.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;
use crate::conversation::MessageSegments;
use crate::llm::LlmMessage;

/// The conversation of a call to `prompt_name`: the system messages, the
/// history an argument holds, and the turn. A prompt with a history and
/// no role messages has its template's text as the turn, as on the
/// interpreter.
///
/// # Safety
/// `message_roles` must be a live Corvid string holding a JSON array of
/// roles, and `messages_ptr` must hold `message_count` Corvid strings,
/// one per role.
pub(super) unsafe fn conversation_of(
    prompt_name: &str,
    message_roles: &CorvidString,
    message_count: i64,
    messages_ptr: i64,
    history_arg: i64,
    llm_args: &[serde_json::Value],
    rendered: &str,
    images: Vec<crate::llm::PromptImage>,
) -> MessageSegments {
    // Role messages go with the first request to each model, as on the
    // interpreter; a repair's retry is its retry text alone.
    let messages: Vec<LlmMessage> = {
        // SAFETY: the caller promises `message_roles` is a live Corvid string.
        let roles: Vec<String> = serde_json::from_str(unsafe { borrow_corvid_string(message_roles) })
            .unwrap_or_else(|err| panic!("internal compiler error: prompt `{prompt_name}` message roles are not JSON: {err}"));
        // SAFETY: the caller promises `message_count` live strings at
        // `messages_ptr`, one per role; the tags name one string per role,
        // and a count that differs stops at the decoder's assertion.
        let texts = unsafe { crate::native_trace::decode_trace_values(&"s".repeat(roles.len()), message_count, messages_ptr) };
        roles
            .into_iter()
            .zip(texts)
            .map(|(role, text)| LlmMessage { role, content: text.as_str().unwrap_or_default().to_owned(), images: Vec::new() })
            .collect()
    };
    let history_index = usize::try_from(history_arg).ok();
    let (system, mut turn): (Vec<_>, Vec<_>) = messages.into_iter().partition(|message| message.role == "system");
    let history = history_index.and_then(|index| llm_args.get(index)).map(crate::conversation::history_from_json).unwrap_or_default();
    // A prompt with a history, or with an image to attach, and no role
    // messages of its own sends its text as the user's message, as on the
    // interpreter.
    if (history_index.is_some() || !images.is_empty()) && system.is_empty() && turn.is_empty() {
        turn.push(LlmMessage { role: "user".to_string(), content: rendered.to_owned(), images: Vec::new() });
    }
    let mut conversation = MessageSegments { system, history, turn };
    conversation.attach_images(images);
    conversation
}

/// The images a prompt's image parameters hold, read and checked as the
/// interpreter reads them (`PromptImage::all_from_argument`): one, none, or
/// as many as a list holds. `image_params` is
/// what compiled code passes: a JSON array of `[position, name]` pairs, or
/// nothing when the prompt takes no image. An argument that is not an
/// image is the message the call stops with.
///
/// # Safety
/// `image_params` must be a live Corvid string.
pub(super) unsafe fn images_of(
    prompt_name: &str,
    image_params: &CorvidString,
    llm_args: &[serde_json::Value],
) -> Result<Vec<crate::llm::PromptImage>, String> {
    // SAFETY: the caller promises `image_params` is a live Corvid string.
    let text = unsafe { borrow_corvid_string(image_params) };
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let positions: Vec<(usize, String)> = serde_json::from_str(text)
        .unwrap_or_else(|err| panic!("internal compiler error: prompt `{prompt_name}` image parameters are not JSON: {err}"));
    let mut images = Vec::with_capacity(positions.len());
    for (position, name) in positions {
        images.extend(crate::llm::PromptImage::all_from_argument(&name, llm_args.get(position).cloned().unwrap_or_default())?);
    }
    Ok(images)
}

/// What compiled code passes for an argument that holds images: its JSON
/// text, as it is recorded.
///
/// # Safety
/// `argument` must be a live Corvid string.
unsafe fn image_argument(argument: &CorvidString) -> serde_json::Value {
    // SAFETY: the caller promises `argument` is a live Corvid string.
    serde_json::from_str(unsafe { borrow_corvid_string(argument) })
        .unwrap_or_else(|err| panic!("internal compiler error: an argument that holds images is not JSON: {err}"))
}

/// What stands in a prompt's text for an argument whose images are known
/// only as it runs, an `Option` or a list, as the interpreter writes it.
/// The caller owns the answer.
///
/// # Safety
/// `argument` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_prompt_images_in_text(argument: CorvidString) -> CorvidString {
    // SAFETY: the caller promises `argument` is a live Corvid string.
    let argument = unsafe { image_argument(&argument) };
    crate::ffi_bridge::string_from_rust(crate::llm::PromptImage::argument_in_text(&argument))
}

/// How many images such an argument sends, for the choice of a model.
///
/// # Safety
/// `argument` must be a live Corvid string.
#[no_mangle]
pub unsafe extern "C" fn corvid_prompt_images_count(argument: CorvidString) -> i64 {
    // SAFETY: the caller promises `argument` is a live Corvid string.
    let argument = unsafe { image_argument(&argument) };
    crate::llm::PromptImage::count_in_argument(&argument) as i64
}

/// Why a conversation cannot be sent to a model.
pub(super) enum ConversationRefusal {
    /// Its history names a role no model accepts: a mistake in the
    /// program's data, which no `try` takes.
    InvalidRole(String),
    /// It does not fit the model's context window even with all of its
    /// history dropped.
    Window(crate::RuntimeError),
}

/// `conversation` as the model with context window `window` is sent it:
/// its recorded text and its messages. History is dropped oldest-first to
/// fit the window, keeping `reserve` tokens for the answer, as on the
/// interpreter. A call with no conversation sends `rendered` alone.
pub(super) fn as_sent_to_model(
    conversation: &MessageSegments,
    prompt_name: &str,
    rendered: &str,
    window: Option<u64>,
    reserve: u64,
) -> Result<(String, Vec<LlmMessage>), ConversationRefusal> {
    if conversation.is_empty() {
        return Ok((rendered.to_owned(), Vec::new()));
    }
    if let Some((index, role)) = conversation.invalid_history_role() {
        return Err(ConversationRefusal::InvalidRole(format!(
            "corvid: prompt `{prompt_name}`: expected history roles system/user/assistant, got `{role}` at history index {index}"
        )));
    }
    let mut fitted = conversation.clone();
    fitted.fit_to_window(prompt_name, window, reserve).map_err(ConversationRefusal::Window)?;
    Ok((fitted.concat(), fitted.flatten()))
}

/// The context window each declared model states, by name, as compiled
/// code passes them: a JSON object, or nothing when no model states one.
///
/// # Safety
/// `context_windows` must be a live Corvid string.
pub(super) unsafe fn context_windows_of(prompt_name: &str, context_windows: &CorvidString) -> std::collections::HashMap<String, u64> {
    // SAFETY: the caller promises `context_windows` is a live Corvid string.
    let text = unsafe { borrow_corvid_string(context_windows) };
    if text.is_empty() {
        Default::default()
    } else {
        serde_json::from_str(text)
            .unwrap_or_else(|err| panic!("internal compiler error: prompt `{prompt_name}` context windows are not JSON: {err}"))
    }
}
