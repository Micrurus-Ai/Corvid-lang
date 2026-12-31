//! A model call recorded before an image that may be left out, or a list of
//! images, was sent as pictures. Its text holds each image's whole record
//! where today's says `[image]`. The call is the same one, and its images
//! are in its recorded arguments, so the trace still replays.

use crate::llm::PromptImage;
use serde_json::Value;

/// `rendered`, the recorded text, as today's release writes it: the record
/// of each argument that holds images replaced by what stands for it now.
/// A prompt with no messages of its own was recorded as its bare text, and
/// one that sends a picture is recorded as the user's message, so that is
/// the second way it may be written; a repair's retry is still bare. None
/// when the text holds no image, and it is compared as it is.
///
/// An argument is known for an image by its shape, which is enough here: a
/// call matches only when its text and its arguments both do, so a record
/// of the program's own with the same two fields can match no other call.
pub(super) fn as_sent_today(rendered: &str, args: &[Value]) -> Vec<String> {
    let mut text = rendered.to_string();
    for argument in args.iter().filter(|argument| holds_images(argument)) {
        text = text.replace(&argument.to_string(), &PromptImage::argument_in_text(argument));
    }
    if text == rendered {
        return Vec::new();
    }
    vec![format!("[user] {text}"), text]
}

fn holds_images(argument: &Value) -> bool {
    match argument {
        Value::Object(fields) => fields.len() == 2 && ["media_type", "data_base64"].iter().all(|field| fields.get(*field).is_some_and(Value::is_string)),
        Value::Array(items) => items.iter().any(holds_images) && items.iter().all(|item| item.is_null() || holds_images(item)),
        _ => false,
    }
}
