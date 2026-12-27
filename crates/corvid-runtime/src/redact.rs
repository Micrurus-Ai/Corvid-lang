//! Secret redaction for trace events.
//!
//! Trace events contain user data — tool args, LLM args, approval args.
//! Some of that data may be a secret (an API key the user passed to a
//! tool, a token derived from an env var). We can't catch every leak,
//! but we can catch the obvious one: the value of any env var whose
//! name ends in `_KEY` / `_TOKEN` / `_SECRET` / `_PASSWORD`. Every
//! occurrence of those values, anywhere inside any string an event holds
//! (`"Bearer <key>"`, a URL's query, JSON written into a string, a map
//! key), is replaced with `<redacted>`.
//!
//! A value shorter than [`MIN_SECRET_LEN`] characters is not treated as
//! a secret: it is guessable in moments, so hiding it protects nothing,
//! and replacing it wherever it appears (`FEATURE_KEY=1` and every `1`)
//! would make a trace unreadable and its replay wrong.
//!
//! Built once when a trace is opened (so we don't re-scan the
//! environment per event) and stored on the `Tracer`. The search is one
//! pass over the text for every secret at once (Aho-Corasick), and
//! costs nothing when no secret is set.

use aho_corasick::{AhoCorasick, MatchKind};
use corvid_trace_schema::TraceEvent;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::Arc;

const SUFFIXES: &[&str] = &["_KEY", "_TOKEN", "_SECRET", "_PASSWORD"];

/// The shortest value, in characters, that is treated as a secret.
/// Shorter values are skipped; see the module documentation.
pub const MIN_SECRET_LEN: usize = 6;

/// Set of secret strings that should be redacted on sight.
#[derive(Clone, Debug, Default)]
pub struct RedactionSet {
    secrets: BTreeSet<String>,
    matchers: Option<Arc<Matchers>>,
}

#[derive(Debug)]
struct Matchers {
    /// Finds each secret's text, longest first where two overlap.
    text: AhoCorasick,
    /// Finds each secret as it is written inside serialized JSON, to
    /// tell cheaply whether an event's line holds a secret at all.
    json: AhoCorasick,
}

impl RedactionSet {
    /// Build from the current process environment.
    pub fn from_env() -> Self {
        let mut set = Self::default();
        for (name, value) in std::env::vars() {
            if name_looks_secret(&name) {
                set.insert(value);
            }
        }
        set.rebuild();
        set
    }

    /// Empty set — used by tests that want to verify the no-redact path.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Manually mark a value as secret. For testing and for values that
    /// don't follow the suffix convention. A value shorter than
    /// [`MIN_SECRET_LEN`] characters is skipped, as from the environment.
    pub fn add(&mut self, value: impl Into<String>) {
        self.insert(value.into());
        self.rebuild();
    }

    fn insert(&mut self, value: String) {
        if value.chars().count() >= MIN_SECRET_LEN {
            self.secrets.insert(value);
        }
    }

    fn rebuild(&mut self) {
        self.matchers = if self.secrets.is_empty() {
            None
        } else {
            let json: Vec<String> = self.secrets.iter().map(|secret| json_written_form(secret)).collect();
            let build = |patterns: &mut dyn Iterator<Item = &str>| {
                AhoCorasick::builder()
                    .match_kind(MatchKind::LeftmostLongest)
                    .build(patterns)
                    .expect("a set of secret texts builds a matcher")
            };
            Some(Arc::new(Matchers {
                text: build(&mut self.secrets.iter().map(String::as_str)),
                json: build(&mut json.iter().map(String::as_str)),
            }))
        };
    }

    /// Whether anything is registered.
    pub fn is_empty(&self) -> bool {
        self.matchers.is_none()
    }

    /// Replace every occurrence of a known secret inside `text`, such as
    /// a URL whose path or query carries a token, a header value, or an
    /// error message that quotes either. Where two secrets overlap, the
    /// longer is removed whole.
    pub fn redact_within(&self, text: &str) -> String {
        match &self.matchers {
            Some(matchers) if matchers.text.is_match(text) => {
                let mut out = String::with_capacity(text.len());
                matchers.text.replace_all_with(text, &mut out, |_, _, out| {
                    out.push_str(crate::secret_arguments::REDACTED_SECRET);
                    true
                });
                out
            }
            _ => text.to_string(),
        }
    }

    /// `text` as [`RedactionSet::redact_within`] gives it, or `None` when
    /// it holds no secret, so the caller keeps its own copy.
    fn redact_within_if_held(&self, text: &str) -> Option<String> {
        let matchers = self.matchers.as_ref()?;
        matchers.text.is_match(text).then(|| self.redact_within(text))
    }

    /// Walk a JSON value and replace every known secret inside each of
    /// its strings and keys, as [`RedactionSet::redact_within`] does for
    /// one text.
    pub fn redact_within_value(&self, value: Value) -> Value {
        if self.is_empty() {
            return value;
        }
        replace_within_value(value, &|text| self.redact_within_if_held(text))
    }

    /// The arguments as a record of the call holds them: each argument
    /// with every secret replaced within it. Replay compares a live call
    /// against its record in this form, so a call that passed a secret
    /// matches the record that holds `<redacted>` in its place.
    pub fn redact_args(&self, args: Vec<Value>) -> Vec<Value> {
        if self.is_empty() {
            return args;
        }
        args.into_iter().map(|v| self.redact_within_value(v)).collect()
    }

    /// `args` as [`RedactionSet::redact_args`] gives them, borrowed
    /// unchanged when they hold no secret.
    pub fn recorded_args<'a>(&self, args: &'a [Value]) -> std::borrow::Cow<'a, [Value]> {
        if self.is_empty() || !args.iter().any(|arg| self.value_holds_secret(arg)) {
            return std::borrow::Cow::Borrowed(args);
        }
        std::borrow::Cow::Owned(self.redact_args(args.to_vec()))
    }

    /// `text` as a record holds it, borrowed unchanged when it holds no
    /// secret.
    pub fn recorded_text<'a>(&self, text: &'a str) -> std::borrow::Cow<'a, str> {
        match self.redact_within_if_held(text) {
            Some(redacted) => std::borrow::Cow::Owned(redacted),
            None => std::borrow::Cow::Borrowed(text),
        }
    }

    fn value_holds_secret(&self, value: &Value) -> bool {
        let Some(matchers) = &self.matchers else { return false };
        match value {
            Value::String(text) => matchers.text.is_match(text),
            Value::Array(items) => items.iter().any(|item| self.value_holds_secret(item)),
            Value::Object(fields) => {
                fields.iter().any(|(key, item)| matchers.text.is_match(key) || self.value_holds_secret(item))
            }
            _ => false,
        }
    }

    /// The event as the trace must hold it, when that differs from the
    /// event: every string inside it, of every kind of event, with each
    /// secret replaced. `line` is the event already serialized; most
    /// events hold no secret, and are told apart by one search of it.
    pub fn redact_event_line(&self, event: &TraceEvent, line: &str) -> Option<Value> {
        let matchers = self.matchers.as_ref()?;
        if !matchers.json.is_match(line) {
            return None;
        }
        let value = serde_json::to_value(event).ok()?;
        Some(self.redact_within_value(value))
    }

    /// The event as a trace written today holds it: each secret replaced
    /// inside every string, by the same rewrite the trace writer applies
    /// ([`RedactionSet::redact_event_line`]). An event that holds no
    /// secret, or one already redacted, comes back unchanged.
    ///
    /// Replay applies this to every recorded event, so a trace an earlier
    /// release wrote with a secret left in it is compared with a live
    /// call, and shown in a divergence message, in the same form as a
    /// trace written today.
    pub fn redact_event(&self, event: TraceEvent) -> TraceEvent {
        if self.is_empty() {
            return event;
        }
        let Ok(line) = serde_json::to_string(&event) else { return event };
        match self.redact_event_line(&event, &line) {
            // An event whose redacted form no longer reads as an event
            // (a secret in a field the schema fixes, such as a kind) is
            // kept as recorded; a live call then differs from it loudly,
            // never silently.
            Some(redacted) => serde_json::from_value(redacted).unwrap_or(event),
            None => event,
        }
    }
}

/// `value` with `replace` applied to every string inside it, map keys
/// included; `replace` answers `None` to keep a string as it is. The one
/// walk every record that takes a secret out of a value uses.
pub(crate) fn replace_within_value(value: Value, replace: &dyn Fn(&str) -> Option<String>) -> Value {
    match value {
        Value::String(text) => match replace(&text) {
            Some(replaced) => Value::String(replaced),
            None => Value::String(text),
        },
        Value::Array(items) => Value::Array(items.into_iter().map(|item| replace_within_value(item, replace)).collect()),
        Value::Object(fields) => Value::Object(
            fields
                .into_iter()
                .map(|(key, item)| (replace(&key).unwrap_or(key), replace_within_value(item, replace)))
                .collect(),
        ),
        other => other,
    }
}

/// How `secret` appears inside a serialized JSON string: escaped as
/// `serde_json` escapes it, without the quotes.
fn json_written_form(secret: &str) -> String {
    let quoted = serde_json::to_string(secret).expect("a string serializes");
    quoted[1..quoted.len() - 1].to_string()
}

fn name_looks_secret(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    SUFFIXES.iter().any(|s| upper.ends_with(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn redact_within_removes_a_secret_embedded_in_text() {
        let mut set = RedactionSet::empty();
        set.add("tok-123");
        set.add("tok-123-long");
        assert_eq!(
            set.redact_within("https://api.example.com/files?key=tok-123-long&x=tok-123"),
            format!(
                "https://api.example.com/files?key={0}&x={0}",
                crate::secret_arguments::REDACTED_SECRET
            )
        );
        assert_eq!(set.redact_within("nothing here"), "nothing here");
    }

    #[test]
    fn name_pattern_matches_common_secret_suffixes() {
        assert!(name_looks_secret("ANTHROPIC_API_KEY"));
        assert!(name_looks_secret("OPENAI_API_KEY"));
        assert!(name_looks_secret("GITHUB_TOKEN"));
        assert!(name_looks_secret("DATABASE_PASSWORD"));
        assert!(name_looks_secret("STRIPE_SECRET"));
        assert!(!name_looks_secret("CORVID_MODEL"));
        assert!(!name_looks_secret("PATH"));
        assert!(!name_looks_secret("HOME"));
    }

    #[test]
    fn redact_within_value_removes_a_secret_inside_any_string_or_key() {
        let mut s = RedactionSet::empty();
        s.add("tok-99999");
        let out = s.redact_within_value(json!({
            "error": "request to /a?k=tok-99999 failed",
            "list": ["tok-99999", 3],
            "tok-99999": true,
        }));
        let text = out.to_string();
        assert!(!text.contains("tok-99999"), "{text}");
        assert_eq!(out["error"], format!("request to /a?k={} failed", crate::secret_arguments::REDACTED_SECRET));
        assert_eq!(out["list"][1], 3);
    }

    #[test]
    fn empty_set_does_not_modify_values() {
        let s = RedactionSet::empty();
        let v = json!({"x": "anything"});
        assert_eq!(s.redact_within_value(v.clone()), v);
        assert!(s.is_empty());
    }

    #[test]
    fn known_secret_strings_get_replaced() {
        let mut s = RedactionSet::empty();
        s.add("sk-test-12345");
        s.add("hunter2");
        let v = json!({
            "args": ["sk-test-12345", "ord_42", {"nested": "hunter2"}],
            "ok": true,
        });
        let out = s.redact_within_value(v);
        assert_eq!(out["args"][0], "<redacted>");
        assert_eq!(out["args"][1], "ord_42");
        assert_eq!(out["args"][2]["nested"], "<redacted>");
        assert_eq!(out["ok"], true);
    }

    #[test]
    fn a_secret_inside_a_longer_argument_is_replaced() {
        let mut s = RedactionSet::empty();
        s.add("fake-secret-value-123");
        let out = s.redact_args(vec![
            json!("Bearer fake-secret-value-123"),
            json!("{\"token\":\"fake-secret-value-123\"}"),
            json!("plain"),
        ]);
        assert_eq!(
            out,
            vec![json!("Bearer <redacted>"), json!("{\"token\":\"<redacted>\"}"), json!("plain")]
        );
    }

    /// A value too short to be a secret (`FEATURE_KEY=1`) is not
    /// replaced wherever its text appears.
    #[test]
    fn a_value_shorter_than_the_minimum_is_not_a_secret() {
        let mut s = RedactionSet::empty();
        s.add("1");
        s.add("abcde");
        assert!(s.is_empty());
        assert_eq!(s.redact_within("version 1, abcde"), "version 1, abcde");
        s.add("abcdef");
        assert_eq!(s.redact_within("x abcdef"), "x <redacted>");
    }

    /// A secret holding characters JSON escapes is still found in a
    /// serialized event line, so the event is redacted, not passed by.
    #[test]
    fn an_event_line_holding_an_escaped_secret_is_redacted() {
        let mut s = RedactionSet::empty();
        s.add("pa\"ss\\word-9");
        let event = TraceEvent::ToolCall {
            ts_ms: 1,
            run_id: "r".into(),
            tool: "t".into(),
            args: vec![json!("user:pa\"ss\\word-9@host")],
        };
        let line = serde_json::to_string(&event).unwrap();
        let value = s.redact_event_line(&event, &line).expect("the line holds the secret");
        assert_eq!(value["args"][0], "user:<redacted>@host");
        let plain = TraceEvent::ToolCall { ts_ms: 1, run_id: "r".into(), tool: "t".into(), args: vec![json!("x")] };
        assert!(s.redact_event_line(&plain, &serde_json::to_string(&plain).unwrap()).is_none());
    }

    /// A recorded event comes back as a trace written today would hold
    /// it, and redacting it again changes nothing, so an already redacted
    /// record is read as it is.
    #[test]
    fn a_recorded_event_is_redacted_as_the_writer_redacts_it_and_only_once() {
        let mut s = RedactionSet::empty();
        s.add("fake-secret-value-123");
        let event = TraceEvent::ToolResult {
            ts_ms: 1,
            run_id: "r".into(),
            tool: "t".into(),
            result: json!({"fake-secret-value-123": ["Bearer fake-secret-value-123"]}),
        };
        let line = serde_json::to_string(&event).unwrap();
        let written = s.redact_event_line(&event, &line).expect("the line holds the secret");
        let redacted = s.redact_event(event);
        assert_eq!(serde_json::to_value(&redacted).unwrap(), written);
        let again = s.redact_event(redacted.clone());
        assert_eq!(serde_json::to_value(&again).unwrap(), serde_json::to_value(&redacted).unwrap());
    }

    #[test]
    fn recorded_args_borrow_what_holds_no_secret() {
        let mut s = RedactionSet::empty();
        s.add("fake-secret-value-123");
        let plain = [json!("a"), json!({"b": [1, "c"]})];
        assert!(matches!(s.recorded_args(&plain), std::borrow::Cow::Borrowed(_)));
        let held = [json!("Bearer fake-secret-value-123")];
        assert_eq!(s.recorded_args(&held).as_ref(), &[json!("Bearer <redacted>")]);
    }

    #[test]
    fn from_env_picks_up_suffixed_vars() {
        let key = "TEST_REDACT_API_KEY";
        let value = "this-is-secret-for-testing";
        std::env::set_var(key, value);
        let s = RedactionSet::from_env();
        assert!(s.secrets.contains(value));
        std::env::remove_var(key);
    }

    #[test]
    fn redact_args_returns_redacted_vector() {
        let mut s = RedactionSet::empty();
        s.add("topsecret");
        let args = vec![json!("topsecret"), json!("plain")];
        let out = s.redact_args(args);
        assert_eq!(out, vec![json!("<redacted>"), json!("plain")]);
    }
}
