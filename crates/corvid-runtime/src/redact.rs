//! Secret redaction for everything the runtime writes about a run.
//!
//! Trace events contain user data: tool args, LLM args, approval args,
//! the text of a failure. Some of that data may be a secret. A value is
//! replaced with `<redacted>` wherever it appears inside any string an
//! event holds (`"Bearer <key>"`, a URL's query, JSON written into a
//! string, a map key), when it is one of these:
//!
//! - **A secret the runtime read as one** ([`crate::known_secrets`]): a
//!   program's `secret(name)`, a connector's declared `auth`, a column's
//!   key, a provider's key, the password inside an address it connects
//!   to. This is the rule: what a value is, whatever its variable is
//!   called. A secret read after a trace was opened is replaced from the
//!   moment it is read.
//! - **A credential inside an address in the environment**: the password
//!   of any variable's value shaped `scheme://user:password@host`, and
//!   the value of a query parameter there whose name is one of the names
//!   below.
//! - **The password of any address in the text itself**:
//!   `postgres://app:<redacted>@db/app`, whether or not the runtime has
//!   seen the password before. The host and path stay.
//! - **The value of an environment variable named like a secret**: a
//!   name that is, or ends in, `KEY`, `TOKEN`, `SECRET` or `PASSWORD`
//!   after a `_` or `-`. This is a net under the rules above, for a
//!   secret the program holds and has not read yet. It is a guess from a
//!   name, and the only one made.
//!
//! A secret is found without the white space around it too. A signing key
//! read from a file ends in a line break, and what quotes it often leaves
//! that out: a line of a log, a program that tidied the value.
//!
//! A value shorter than [`MIN_SECRET_LEN`] characters is not treated as
//! a secret: it is guessable in moments, so hiding it protects nothing,
//! and replacing it wherever it appears (`FEATURE_KEY=1` and every `1`)
//! would make a trace unreadable and its replay wrong.
//!
//! Built when a trace is opened and stored on the `Tracer`. The search is
//! one pass over the text for every secret at once (Aho-Corasick), and
//! is rebuilt only when a secret was noted since it was last built.

use aho_corasick::{AhoCorasick, MatchKind};
use corvid_trace_schema::TraceEvent;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use corvid_text::secret_names::{name_looks_secret, MIN_SECRET_LEN};

/// Set of secret strings that should be redacted on sight.
#[derive(Default)]
pub struct RedactionSet {
    secrets: BTreeSet<String>,
    /// Finds this set's own secrets.
    matchers: Option<Arc<Matchers>>,
    /// Set for a set built from the process: it also replaces every
    /// secret the process has noted, and the password of any address.
    process: Option<Mutex<Followed>>,
}

/// The matchers of a set built from the process, over its own secrets
/// and every secret noted when they were built.
#[derive(Default)]
struct Followed {
    /// `known_secrets::grown()` when `matchers` was built; `None` before.
    built_at: Option<u64>,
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

impl Matchers {
    fn over<'a>(secrets: impl Iterator<Item = &'a String>) -> Option<Arc<Self>> {
        // Each secret as it is, and without the white space around it. The
        // longer is matched first, so a text that holds the whole of it is
        // recorded as it always was, and an older trace still replays.
        let texts: BTreeSet<&str> = secrets
            .flat_map(|secret| [secret.as_str(), secret.trim()])
            .filter(|text| text.chars().count() >= MIN_SECRET_LEN)
            .collect();
        if texts.is_empty() {
            return None;
        }
        let json: Vec<String> = texts.iter().map(|text| json_written_form(text)).collect();
        let build = |patterns: &mut dyn Iterator<Item = &str>| {
            AhoCorasick::builder()
                .match_kind(MatchKind::LeftmostLongest)
                .build(patterns)
                .expect("a set of secret texts builds a matcher")
        };
        Some(Arc::new(Self { text: build(&mut texts.iter().copied()), json: build(&mut json.iter().map(String::as_str)) }))
    }
}

/// Never prints a secret: a `{:?}` in a log line or a panic message
/// shows how many the set holds.
impl std::fmt::Debug for RedactionSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RedactionSet").field("secrets", &self.secrets.len()).field("from_the_process", &self.process.is_some()).finish()
    }
}

impl Clone for RedactionSet {
    fn clone(&self) -> Self {
        // A copy builds its own matchers: it may be given secrets the
        // original does not hold.
        Self { secrets: self.secrets.clone(), matchers: self.matchers.clone(), process: self.process.as_ref().map(|_| Mutex::default()) }
    }
}

impl RedactionSet {
    /// Build from the process: the secrets it has noted and will note
    /// ([`crate::known_secrets`]), the credentials inside the addresses
    /// its environment holds, and the value of each variable named like
    /// a secret. See the module documentation for each rule.
    pub fn from_env() -> Self {
        let mut set = Self::default();
        // A variable whose value is not text cannot appear in text.
        for (name, value) in std::env::vars_os() {
            let (Some(name), Some(value)) = (name.to_str(), value.to_str()) else { continue };
            for credential in corvid_text::address_credentials::address_credentials(value, &name_looks_secret) {
                set.insert(credential);
            }
            if name_looks_secret(name) {
                set.insert(value.to_string());
            }
        }
        set.process = Some(Mutex::default());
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
        self.matchers = Matchers::over(self.secrets.iter());
        if let Some(followed) = &mut self.process {
            *followed = Mutex::default();
        }
    }

    /// The matchers to search with now: this set's own, or, for a set
    /// built from the process, its own with every secret noted so far.
    fn matchers(&self) -> Option<Arc<Matchers>> {
        let Some(followed) = &self.process else { return self.matchers.clone() };
        let mut followed = followed.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // Read the count before the secrets, so a secret noted between
        // the two is searched for now and the matchers are built again.
        let grown = crate::known_secrets::grown();
        if followed.built_at != Some(grown) {
            let noted = crate::known_secrets::all();
            followed.matchers = if noted.is_empty() {
                self.matchers.clone()
            } else {
                let all: BTreeSet<&String> = self.secrets.iter().chain(&noted).collect();
                Matchers::over(all.iter().copied())
            };
            followed.built_at = Some(grown);
        }
        followed.matchers.clone()
    }

    /// Whether nothing is ever replaced. A set built from the process is
    /// never empty: it replaces the password of any address.
    pub fn is_empty(&self) -> bool {
        self.process.is_none() && self.matchers.is_none()
    }

    /// Replace every occurrence of a known secret inside `text`, such as
    /// a URL whose path or query carries a token, a header value, or an
    /// error message that quotes either. Where two secrets overlap, the
    /// longer is removed whole.
    pub fn redact_within(&self, text: &str) -> String {
        self.redact_within_if_held(text).unwrap_or_else(|| text.to_string())
    }

    /// `text` as [`RedactionSet::redact_within`] gives it, or `None` when
    /// it holds no secret, so the caller keeps its own copy.
    fn redact_within_if_held(&self, text: &str) -> Option<String> {
        let by_value = self.matchers().filter(|matchers| matchers.text.is_match(text)).map(|matchers| {
            let mut out = String::with_capacity(text.len());
            matchers.text.replace_all_with(text, &mut out, |_, _, out| {
                out.push_str(crate::secret_arguments::REDACTED_SECRET);
                true
            });
            out
        });
        if self.process.is_some() {
            if let Some(by_shape) = corvid_text::library_error::address_passwords_redacted(by_value.as_deref().unwrap_or(text)) {
                return Some(by_shape);
            }
        }
        by_value
    }

    /// Whether `text` holds anything this set replaces.
    fn holds(&self, matchers: Option<&Matchers>, text: &str) -> bool {
        matchers.is_some_and(|matchers| matchers.text.is_match(text))
            || (self.process.is_some() && corvid_text::library_error::address_passwords_redacted(text).is_some())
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
        if self.is_empty() {
            return std::borrow::Cow::Borrowed(args);
        }
        let matchers = self.matchers();
        if !args.iter().any(|arg| self.value_holds_secret(matchers.as_deref(), arg)) {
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

    fn value_holds_secret(&self, matchers: Option<&Matchers>, value: &Value) -> bool {
        match value {
            Value::String(text) => self.holds(matchers, text),
            Value::Array(items) => items.iter().any(|item| self.value_holds_secret(matchers, item)),
            Value::Object(fields) => fields.iter().any(|(key, item)| self.holds(matchers, key) || self.value_holds_secret(matchers, item)),
            _ => false,
        }
    }

    /// The event as the trace must hold it, when that differs from the
    /// event: every string inside it, of every kind of event, with each
    /// secret replaced. `line` is the event already serialized; most
    /// events hold no secret, and are told apart by one search of it.
    pub fn redact_event_line(&self, event: &TraceEvent, line: &str) -> Option<Value> {
        if self.is_empty() {
            return None;
        }
        let matchers = self.matchers();
        let by_value = matchers.as_deref().is_some_and(|matchers| matchers.json.is_match(line));
        // An address with a password has both of these; few lines do.
        let by_shape = self.process.is_some() && line.contains("://") && line.contains('@');
        if !by_value && !by_shape {
            return None;
        }
        let value = serde_json::to_value(event).ok()?;
        // A line that only looked as if it held an address with a
        // password is written as it was serialized.
        if !by_value && !self.value_holds_secret(matchers.as_deref(), &value) {
            return None;
        }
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

/// The redaction every part of this process shares when it is not
/// writing a trace of its own: a library's error made into text, a line
/// for the log. Built from the process once, and it replaces every secret
/// noted since ([`crate::known_secrets`]).
pub fn of_the_process() -> &'static RedactionSet {
    static OF_THE_PROCESS: std::sync::OnceLock<RedactionSet> = std::sync::OnceLock::new();
    OF_THE_PROCESS.get_or_init(RedactionSet::from_env)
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

    /// A key kept with its last line break, as a key file has one, is
    /// found where that is left out, and where it is not.
    #[test]
    fn a_secret_is_found_without_the_white_space_around_it() {
        let hidden = crate::secret_arguments::REDACTED_SECRET;
        let mut set = RedactionSet::empty();
        set.add("-----FAKE KEY-----\nfake-body\n-----END FAKE KEY-----\n");
        set.add("  fake-padded-key ");
        assert_eq!(set.redact_within("key: -----FAKE KEY-----\nfake-body\n-----END FAKE KEY-----"), format!("key: {hidden}"));
        assert_eq!(set.redact_within("[-----FAKE KEY-----\nfake-body\n-----END FAKE KEY-----\n]"), format!("[{hidden}]"), "the whole of it, as before");
        assert_eq!(set.redact_within("with fake-padded-key."), format!("with {hidden}."));
        // What is left once the white space goes may be too short to be a
        // secret, and then hides nothing else.
        let mut short = RedactionSet::empty();
        short.add(format!("a{}", " ".repeat(MIN_SECRET_LEN)));
        assert_eq!(short.redact_within("a b a"), "a b a");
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

    /// The name rule is a whole word at the end: `KEY` after `_` or `-`,
    /// or the name itself, never the end of another word.
    #[test]
    fn a_name_that_only_ends_in_the_letters_is_not_a_secrets_name() {
        for name in ["api_key", "access-token", "key", "PASSWORD", "client_secret"] {
            assert!(name_looks_secret(name), "{name}");
        }
        for name in ["MONKEY", "TURKEY_COUNT", "page", "sslmode", "KEYBOARD"] {
            assert!(!name_looks_secret(name), "{name}");
        }
    }

    /// A set built from the process replaces a secret noted after it was
    /// built, and a copy of it does too.
    #[test]
    fn a_secret_noted_after_the_set_was_built_is_replaced() {
        let set = RedactionSet::from_env();
        let copy = set.clone();
        assert_eq!(set.redact_within("before fake-noted-after-the-set"), "before fake-noted-after-the-set");
        crate::known_secrets::note("fake-noted-after-the-set");
        assert_eq!(set.redact_within("after fake-noted-after-the-set"), "after <redacted>");
        assert_eq!(copy.redact_within("after fake-noted-after-the-set"), "after <redacted>");
        // A set made by hand replaces only what it was given.
        let mut by_hand = RedactionSet::empty();
        by_hand.add("something-else");
        assert_eq!(by_hand.redact_within("fake-noted-after-the-set"), "fake-noted-after-the-set");
    }

    /// A set built from the process replaces the password of an address
    /// it has never seen, keeps the rest of the address, and leaves an
    /// event that only looks like one as it was serialized.
    #[test]
    fn the_password_of_any_address_is_replaced_by_a_set_built_from_the_process() {
        let set = RedactionSet::from_env();
        assert!(!set.is_empty());
        assert_eq!(
            set.redact_within("open postgres://app:fake-address-password@db.example:5432/orders?sslmode=require now"),
            "open postgres://app:<redacted>@db.example:5432/orders?sslmode=require now"
        );
        let event = |arg: &str| TraceEvent::ToolCall { ts_ms: 1, run_id: "r".into(), tool: "t".into(), args: vec![json!(arg)] };
        let with_password = event("redis://worker:fake-address-password@cache.example/0");
        let written = set.redact_event_line(&with_password, &serde_json::to_string(&with_password).unwrap()).expect("the address holds a password");
        assert_eq!(written["args"][0], "redis://worker:<redacted>@cache.example/0");
        let without = event("see https://example.com/docs and write to someone@example.com");
        assert!(set.redact_event_line(&without, &serde_json::to_string(&without).unwrap()).is_none());
        // A set made by hand does not: a test that wants no redaction gets none.
        assert_eq!(RedactionSet::empty().redact_within("redis://worker:fake-address-password@cache.example/0"), "redis://worker:fake-address-password@cache.example/0");
    }

    /// The credentials inside an address-shaped variable are replaced
    /// wherever they appear, whatever the variable is called.
    #[test]
    fn from_env_picks_up_the_credentials_inside_an_address() {
        std::env::set_var("TEST_REDACT_ORDERS_DATABASE", "postgres://app:fake-password-in-an-address@db.example/orders?api_key=fake-key-in-an-address&page=200000");
        let set = RedactionSet::from_env();
        std::env::remove_var("TEST_REDACT_ORDERS_DATABASE");
        assert_eq!(set.redact_within("the password fake-password-in-an-address alone"), "the password <redacted> alone");
        assert_eq!(set.redact_within("the key fake-key-in-an-address alone"), "the key <redacted> alone");
        assert_eq!(set.redact_within("db.example page 200000"), "db.example page 200000");
    }

    /// `{:?}` of a set says how many secrets it holds, never which.
    #[test]
    fn a_set_printed_for_debugging_shows_no_secret() {
        let mut set = RedactionSet::empty();
        set.add("fake-secret-in-a-debug-line");
        let printed = format!("{set:?}");
        assert!(!printed.contains("fake-secret-in-a-debug-line"), "the set's debug form printed a secret");
        assert!(printed.contains("secrets: 1"), "{printed}");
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
