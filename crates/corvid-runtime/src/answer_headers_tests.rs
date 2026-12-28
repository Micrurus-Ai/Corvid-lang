use crate::answer_headers::{carries_sign_in, compresses, is_private, Made};

#[test]
fn an_answer_the_program_made_for_a_signed_in_caller_is_private() {
    assert!(is_private(Made::ByTheProgram, true));
    assert!(!is_private(Made::ByTheProgram, false));
}

#[test]
fn a_fixed_file_is_not_private_whoever_asks() {
    let file = Made::AFixedFile { needs_sign_in: false };
    assert!(!is_private(file, true));
    assert!(!is_private(file, false));
    assert!(is_private(Made::AFixedFile { needs_sign_in: true }, true));
}

#[test]
fn a_private_answer_is_never_compressed() {
    assert!(!compresses(true, "text/html; charset=utf-8"));
    assert!(!compresses(true, "application/json"));
    assert!(compresses(false, "text/html; charset=utf-8"));
    assert!(compresses(false, "application/json"));
    assert!(compresses(false, "text/css"));
    assert!(compresses(false, "text/javascript"));
    assert!(compresses(false, "image/svg+xml"));
}

#[test]
fn a_stream_and_what_is_already_compressed_are_sent_as_they_are() {
    for media in ["text/event-stream", "image/png", "Image/JPEG", "audio/mpeg", "video/mp4", "font/woff2", "application/zip", "application/gzip", "application/octet-stream", ""] {
        assert!(!compresses(false, media), "{media}");
    }
}

#[test]
fn the_module_can_be_written_into_a_built_server() {
    assert!(crate::ANSWER_HEADERS_SOURCE.contains("pub fn compresses("));
    assert!(!crate::ANSWER_HEADERS_SOURCE.contains("crate::"), "the module names nothing else in the crate");
    assert!(!crate::ANSWER_HEADERS_SOURCE.contains("use "), "the module uses only names it defines and the standard library's prelude");
}

#[test]
fn the_feed_says_private_by_the_same_words() {
    assert_eq!(crate::activity_feed::CACHE_CONTROL, crate::answer_headers::PRIVATE);
}

#[test]
fn a_request_with_a_session_or_a_token_carries_a_sign_in() {
    let session = crate::route_policy::SESSION_COOKIE;
    assert!(carries_sign_in(true, &[], session));
    assert!(carries_sign_in(false, &["theme=dark; corvid_session=abc"], session));
    assert!(carries_sign_in(false, &["theme=dark", "corvid_session=abc"], session));
    assert!(!carries_sign_in(false, &["corvid_session="], session));
    assert!(!carries_sign_in(false, &["corvid_csrf=abc; my_corvid_session=abc"], session));
    assert!(!carries_sign_in(false, &[], session));
}
