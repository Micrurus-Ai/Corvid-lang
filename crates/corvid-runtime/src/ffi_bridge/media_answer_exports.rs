//! A route's media answer in a built server's route runner
//! (`docs/proposals/built-servers-answer-with-media.md`).
//!
//! A route declared `-> image png` or `-> audio mp3` returns `Bytes`. The
//! runner checks they are the promised format, by the check `corvid serve`
//! makes (`crate::media_answer_mismatch`), and answers through the answer
//! envelope ([`super::ANSWER_EXIT`]): `200` with a `media` body carrying the
//! media type and the bytes in their canonical base64url text, which the
//! server decodes and sends raw; or serve's `500 media_response_format`.

use serde_json::{json, Value};

/// Answer the route's `answer`, the public JSON of its `Bytes`, as the
/// media `promised`, and end the run.
pub(super) fn answer(promised: corvid_ast::MediaName, answer: &Value) -> ! {
    let media_type = promised.format().media_type;
    let bytes = answer
        .as_str()
        .and_then(|text| corvid_crypto::Bytes::from_base64_url(text).ok())
        .unwrap_or_else(|| super::route_runner_exports::stop("internal compiler error: a media route's answer is not `Bytes`".into()));
    if let Some(detail) = crate::media_answer_mismatch(promised.kind(), media_type, bytes.as_slice()) {
        super::route_runner_exports::answer_envelope(500, json!({ "error": crate::MEDIA_RESPONSE_FORMAT, "detail": detail }));
    }
    // The envelope `answer_envelope` writes, with a body the server sends
    // raw under its media type.
    let envelope = json!({
        "status": 200,
        "location": null,
        "set_cookies": [],
        "body": { "media": { "media_type": media_type, "bytes": bytes.to_base64_url() } },
    });
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(envelope.to_string().as_bytes());
    let _ = out.flush();
    super::process_end::end_process(super::ANSWER_EXIT)
}
