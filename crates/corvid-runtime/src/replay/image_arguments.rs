//! A model call recorded before an image that may be left out, or a list of
//! images, was sent as pictures. Its text holds each image's whole record
//! where today's says `[image]`. The call is the same one, and its images
//! are in its recorded arguments, so the trace still replays.

use crate::llm::PromptImage;
use serde_json::Value;

/// The ways today's release may write `rendered`, the text recorded for a
/// call with `args`; none when no argument holds an image, and the text is
/// compared as it is.
///
/// The record of each argument that holds images is replaced by what stands
/// for it now. A prompt with no messages of its own was recorded as its bare
/// text, and one that sends a picture is recorded as the user's message,
/// whether or not its text says where the picture is; a repair's retry is
/// still bare. So each text is given both ways.
///
/// An argument is known for an image by its shape, which is enough here: a
/// call matches only when its text and its arguments both do, so a record
/// of the program's own with the same two fields can match no other call.
pub(super) fn as_sent_today(rendered: &str, args: &[Value]) -> Vec<String> {
    let mut records: Vec<(String, String)> =
        args.iter().filter(|argument| holds_images(argument)).map(|argument| (argument.to_string(), PromptImage::argument_in_text(argument))).collect();
    if records.is_empty() {
        return Vec::new();
    }
    // The longest first: a list's record holds those of its images, which
    // another argument may be.
    records.sort_by_key(|(record, _)| std::cmp::Reverse(record.len()));
    let text = replaced(rendered, &records);
    vec![format!("[user] {text}"), text]
}

/// `text` with each record in it replaced, read once from its start, so
/// what one replacement writes is never read by another.
fn replaced(text: &str, records: &[(String, String)]) -> String {
    let mut written = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        match records.iter().find(|(record, _)| rest.starts_with(record.as_str())) {
            Some((record, stands_for_it)) => {
                written.push_str(stands_for_it);
                rest = &rest[record.len()..];
            }
            None => {
                written.push(next);
                rest = &rest[next.len_utf8()..];
            }
        }
    }
    written
}

fn holds_images(argument: &Value) -> bool {
    match argument {
        Value::Object(fields) => fields.len() == 2 && ["media_type", "data_base64"].iter().all(|field| fields.get(*field).is_some_and(Value::is_string)),
        Value::Array(items) => items.iter().any(holds_images) && items.iter().all(|item| item.is_null() || holds_images(item)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn image(data: &str) -> Value {
        json!({ "media_type": "image/png", "data_base64": data })
    }

    /// An image beside a list that holds the same one: each is replaced as
    /// the argument it is, whichever comes first.
    #[test]
    fn an_image_and_a_list_that_holds_it_are_each_replaced_whole() {
        let (one, list) = (image("AAAA"), json!([image("AAAA"), image("AAAA")]));
        let text = format!("Is {one} in {list}? Größe {one}");
        for args in [[one.clone(), list.clone()], [list, one]] {
            assert_eq!(as_sent_today(&text, &args)[1], "Is [image] in [image], [image]? Größe [image]");
        }
    }

    /// A picture the text does not place is sent all the same, so the call
    /// is recorded as the user's message now.
    #[test]
    fn a_picture_the_text_does_not_place_still_labels_it() {
        assert_eq!(as_sent_today("Describe it.", &[image("AAAA")]), ["[user] Describe it.", "Describe it."]);
        assert!(as_sent_today("Describe it.", &[json!("AAAA"), json!(null), json!([])]).is_empty(), "no picture, one way to write it");
    }
}
