//! How a server answers a request for one of its fixed files: the `ETag`,
//! a `304` for a copy the browser already holds, and how long it may keep
//! it. Both servers answer by this rule. It takes and gives plain values,
//! with no server's types, so any server can call it.

use sha2::{Digest, Sha256};

/// A file's tag: the hex SHA-256 of its bytes, computed once when the
/// server starts.
pub fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_answered_with_its_tag_and_kept_only_while_checked() {
        let tag = digest(b"logo");
        let fresh = answer(&tag, false, None, &[]);
        assert_eq!(fresh, AssetAnswer { status: 200, etag: Some(format!("\"{tag}\"")), cache_control: "no-cache", sends_body: true });
    }

    #[test]
    fn a_copy_the_browser_holds_is_answered_not_modified() {
        let tag = digest(b"logo");
        let quoted = format!("\"{tag}\"");
        for held in [quoted.clone(), format!("W/{quoted}"), format!("\"other\", {quoted}"), "*".to_string()] {
            let answered = answer(&tag, false, None, &[held.as_str()]);
            assert_eq!((answered.status, answered.sends_body), (304, false), "{held}");
            assert_eq!(answered.etag.as_deref(), Some(quoted.as_str()), "{held}");
        }
        assert_eq!(answer(&tag, false, None, &["\"other\""]).status, 200);
    }

    #[test]
    fn a_versioned_script_is_kept_a_year_at_its_own_version_and_not_found_at_another() {
        let tag = digest(b"script");
        let own = format!("v={tag}");
        assert_eq!(answer(&tag, true, Some(&own), &[]).cache_control, "public, max-age=31536000, immutable");
        let other = answer(&tag, true, Some("v=old"), &[]);
        assert_eq!(other, AssetAnswer { status: 404, etag: None, cache_control: "no-store", sends_body: false });
        // With no version asked, it is checked each time like any file.
        assert_eq!(answer(&tag, true, None, &[]).cache_control, "no-cache");
        // An unversioned file ignores a version in the query.
        assert_eq!(answer(&tag, false, Some("v=old"), &[]).status, 200);
    }
}
