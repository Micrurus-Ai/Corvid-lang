//! The headers both Corvid servers decide for an answer: whether a cache
//! may keep it, whether it is compressed, and the header that names the
//! request. `corvid serve` and a built server ask these functions and keep
//! no rule of their own (`docs/proposals/the-two-servers-send-the-same-headers.md`).
//!
//! `corvid serve` calls this module from the runtime. A built server is a
//! separate program that cannot depend on the runtime, so `corvid build`
//! writes this file's text into the server it generates
//! (`ANSWER_HEADERS_SOURCE`), as it writes `asset_cache`. That is why this
//! file uses only the standard library and names nothing else in the crate,
//! and why its tests live beside it in `answer_headers_tests.rs`.

/// The `Cache-Control` of an answer that is one person's: no cache may
/// keep it, the browser's included.
pub const PRIVATE: &str = "private, no-store";

/// The header every answer names its request in, with the id the server's
/// log line for that request carries.
pub const REQUEST_ID: &str = "x-corvid-request-id";

/// What made an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Made {
    /// The program: a route, an action, a page, a refusal or a redirect
    /// it gave, or an answer the server gives for the program, such as the
    /// approvals or the activity feed.
    ByTheProgram,
    /// One of the server's fixed files: an asset or the page script. The
    /// same bytes for everyone. `needs_sign_in` is a file only a signed-in
    /// caller may fetch; none is today.
    AFixedFile { needs_sign_in: bool },
}

/// Whether an answer is one person's, and so is sent with [`PRIVATE`] and
/// never compressed: an answer the program made for a caller who was
/// signed in (a session, a bearer token or an assistant's grant). A fixed
/// file is the same for everyone and is never private, unless only a
/// signed-in caller may fetch it.
pub fn is_private(made: Made, caller_signed_in: bool) -> bool {
    match made {
        Made::ByTheProgram => caller_signed_in,
        Made::AFixedFile { needs_sign_in } => needs_sign_in,
    }
}

/// Whether a request carries a sign-in: an `Authorization` header (a
/// bearer token or an assistant's grant), or a session cookie named
/// `session_cookie` with a value. The rule is whether the request carries
/// one, not whether it is still good: an answer to a caller whose session
/// has just ended is kept out of caches too, which costs nothing and
/// cannot leak.
pub fn carries_sign_in(has_authorization: bool, cookie_headers: &[&str], session_cookie: &str) -> bool {
    has_authorization
        || cookie_headers.iter().flat_map(|header| header.split(';')).any(|pair| {
            let mut parts = pair.trim().splitn(2, '=');
            parts.next() == Some(session_cookie) && parts.next().is_some_and(|value| !value.is_empty())
        })
}

/// The smallest answer, in bytes, that is worth compressing; a smaller one
/// is sent as it is.
pub const SMALLEST_COMPRESSED: u16 = 32;

/// Whether an answer of `content_type` is compressed for a request whose
/// `Accept-Encoding` asks for it.
///
/// A private answer never is: a signed-in page carries a form's token
/// beside text the person typed, and compressing the two together lets
/// someone who can see the sizes of encrypted answers read the token, one
/// guess at a time (the attack named BREACH). A stream is never compressed,
/// so each event goes out as it is written, and neither is a kind that is
/// already compressed: an image, audio, video, an archive or a font.
pub fn compresses(private: bool, content_type: &str) -> bool {
    if private {
        return false;
    }
    let media = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if media.is_empty() || media == "text/event-stream" {
        return false;
    }
    let already = ["image/", "audio/", "video/", "font/"];
    if already.iter().any(|kind| media.starts_with(kind)) && media != "image/svg+xml" {
        return false;
    }
    !matches!(
        media.as_str(),
        "application/zip" | "application/gzip" | "application/x-gzip" | "application/zstd" | "application/octet-stream"
    )
}
