//! How a server answers a request for one of its fixed files: the `ETag`,
//! a `304` for a copy the browser already holds, and how long it may keep
//! it. Both servers answer by this rule. It takes and gives plain values,
//! with no server's types, so any server can call it.
//!
//! `corvid serve` calls this module from the runtime. A built server is a
//! separate program that cannot depend on the runtime, so `corvid build`
//! writes this file's text into the server it generates
//! (`ASSET_CACHE_SOURCE`), as it writes `route_path`. That is why this file
//! uses only the standard library and names nothing else in the crate, and
//! why its tests live beside it in `asset_cache_tests.rs`. A file's tag is
//! `asset_tag::digest`, which a built server's build computes.

/// How to answer one request for a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetAnswer {
    pub status: u16,
    /// The `ETag` header, when the answer carries one.
    pub etag: Option<String>,
    /// The `Cache-Control` header.
    pub cache_control: &'static str,
    /// Whether the file's bytes and media type go with the answer.
    pub sends_body: bool,
}

/// The answer to a request for the file whose tag is `digest`.
///
/// A `versioned` file is a compiled script a page asks for as
/// `?v=<digest>`. At its own version it may be kept for a year, and at
/// another version it is not found. `query` is the request's query string
/// and `if_none_match` its `If-None-Match` header values. A tag the browser
/// already holds, or `*`, is answered `304` with no body.
pub fn answer(digest: &str, versioned: bool, query: Option<&str>, if_none_match: &[&str]) -> AssetAnswer {
    let version = format!("v={digest}");
    let immutable = versioned && query == Some(version.as_str());
    let wrong_version = versioned && !immutable && query.is_some_and(|q| q.split('&').any(|part| part == "v" || part.starts_with("v=")));
    if wrong_version {
        return AssetAnswer { status: 404, etag: None, cache_control: "no-store", sends_body: false };
    }
    let etag = format!("\"{digest}\"");
    let cache_control = if immutable { "public, max-age=31536000, immutable" } else { "no-cache" };
    let cached = if_none_match
        .iter()
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .any(|tag| tag == "*" || tag.trim_start_matches("W/").as_bytes() == etag.as_bytes());
    AssetAnswer { status: if cached { 304 } else { 200 }, etag: Some(etag), cache_control, sends_body: !cached }
}

