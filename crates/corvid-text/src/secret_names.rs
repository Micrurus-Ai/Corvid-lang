//! Which names say a value is a secret, and how short a secret may be.
//!
//! The runtime's redaction and a built server's own log both follow this
//! one rule, so a value hidden in one is hidden in the other. It uses only
//! the standard library, because `corvid build` writes this file's text
//! into the server it generates.

/// The names that say a variable or a query parameter holds a secret.
pub const SECRET_NAMES: &[&str] = &["KEY", "TOKEN", "SECRET", "PASSWORD"];

/// The shortest value, in characters, that is treated as a secret.
/// A shorter value is guessable in moments, so hiding it protects
/// nothing, and replacing it wherever it appears would make the text
/// unreadable.
pub const MIN_SECRET_LEN: usize = 6;

/// Whether `name`, of an environment variable or a query parameter, says
/// it holds a secret: it is one of [`SECRET_NAMES`], or ends in one after
/// a `_` or a `-` (`OPENAI_API_KEY`, `api_key`, `access-token`, `key`).
/// This is the one guess made from a name.
pub fn name_looks_secret(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    SECRET_NAMES.iter().any(|secret| match upper.strip_suffix(secret) {
        Some(before) => before.is_empty() || before.ends_with(['_', '-']),
        None => false,
    })
}
