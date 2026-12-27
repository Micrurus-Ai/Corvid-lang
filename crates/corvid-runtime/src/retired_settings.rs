//! Settings a server once read from its environment and reads no longer,
//! because each promised a protection it did not give. A server started
//! with one set refuses to start and says so: an operator who set it
//! believes something about the server that is not true, and a start that
//! ignores it would leave them believing it.
//!
//! `corvid serve`, a built server and `corvid doctor` all read this one
//! list. A built server is not linked against this crate, so its template
//! is rendered with [`RETIRED`].

/// Each retired setting's name, and the whole line a server says when it
/// is set: what the setting did, that it is gone, and what to do instead.
/// A line never shows the setting's value.
pub const RETIRED: &[(&str, &str)] = &[
    (
        "CORVID_REQUIRE_AUTH",
        "`CORVID_REQUIRE_AUTH` is set, and no server reads it any more: it only checked that a request had an `Authorization: Bearer` header and never checked the token, so any token was let in. Remove the setting. To let in only a signed-in person or an assistant they granted, write `requires` on the route or action, such as `requires authenticated`",
    ),
    (
        "CORVID_RATE_LIMIT_REQUESTS",
        "`CORVID_RATE_LIMIT_REQUESTS` is set, and no server reads it any more: it counted every request since the server started and, past that number, answered 429 to every caller until a restart, which is not a rate limit. Remove the setting. Corvid has no rate limit for requests yet; until it has one, limit them at the proxy or load balancer in front of this server",
    ),
];

/// What a server says above the lines, as a built server says it above
/// every setting it cannot start with.
pub const CANNOT_START: &str = "this server cannot start until these settings are fixed:";

/// The line for each retired setting this process was started with. A
/// setting that is unset or empty is not set.
pub fn set_in_environment() -> Vec<&'static str> {
    set_in(|name| std::env::var(name).ok())
}

/// [`set_in_environment`] for settings read some other way.
pub fn set_in(read: impl Fn(&str) -> Option<String>) -> Vec<&'static str> {
    RETIRED
        .iter()
        .filter(|(name, _)| read(name).is_some_and(|value| !value.trim().is_empty()))
        .map(|(_, line)| *line)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{set_in, RETIRED};

    #[test]
    fn a_retired_setting_that_is_set_is_one_line_naming_it() {
        for (name, line) in RETIRED {
            let said = set_in(|asked| (asked == *name).then(|| "anything-at-all".to_string()));
            assert_eq!(said, vec![*line]);
            assert!(line.starts_with(&format!("`{name}` is set, and no server reads it any more: ")), "{line}");
            assert!(line.contains("Remove the setting."), "{line}");
            assert!(!line.contains("anything-at-all"), "{line}");
        }
    }

    #[test]
    fn a_value_that_meant_off_is_refused_too() {
        // The setting is gone: `0` and `false` are named like any other
        // value, so no spelling is silently ignored.
        assert_eq!(set_in(|_| Some("0".to_string())).len(), RETIRED.len());
        assert_eq!(set_in(|_| Some("false".to_string())).len(), RETIRED.len());
    }

    #[test]
    fn an_unset_or_empty_setting_is_not_named() {
        assert!(set_in(|_| None).is_empty());
        assert!(set_in(|_| Some("  ".to_string())).is_empty());
    }

    #[test]
    fn each_line_says_what_protects_a_server_instead() {
        let line = |name: &str| RETIRED.iter().find(|(named, _)| *named == name).unwrap().1;
        assert!(line("CORVID_REQUIRE_AUTH").contains("write `requires` on the route or action"));
        assert!(line("CORVID_RATE_LIMIT_REQUESTS").contains("limit them at the proxy or load balancer"));
    }
}
