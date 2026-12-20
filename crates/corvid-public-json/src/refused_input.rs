//! A refused input: the values of a request that were refused, and the
//! body that answers them (docs/proposals/one-shape-for-a-refused-input.md).
//!
//! [`RefusedInput::to_json`] is the one place that body is written, and
//! [`Refused::entry`] the one place an entry of its `refused` list is.
//! `corvid serve` and a built server both answer through them, so a refused
//! value reads the same whichever server ran the program.
//!
//! Today the answer differs by how a value arrived and by which kind of
//! rule refused it: the `error` code, the keys beside the list, the words
//! of `message` and the encoding of `found`. This type carries those
//! differences; the later slices of the proposal remove them one at a
//! time. Every entry says which part of the request its value was sent
//! in, as `in` ([`Sent::part`]).

use serde_json::{json, Value};

use crate::JsonDecodeError;

/// Where a refused value was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sent {
    /// A segment of a route's path.
    Path,
    /// A route's query string.
    Query,
    /// A route's JSON body.
    Body,
    /// A route's form body.
    Form,
    /// JSON to an action that takes one record, which is its whole input.
    ActionJson,
    /// JSON to an action that takes several parameters, one field each.
    ActionParameter,
    /// A form to an action.
    ActionForm,
    /// A flag of `corvid act`.
    Flag,
}

impl Sent {
    /// Every way a value is sent.
    pub const ALL: [Sent; 8] =
        [Sent::Path, Sent::Query, Sent::Body, Sent::Form, Sent::ActionJson, Sent::ActionParameter, Sent::ActionForm, Sent::Flag];

    /// The part of the request a value sent so is in, as an entry's `in`
    /// says it: `path`, `query` or `body`, the words OpenAPI uses. A form
    /// is a body, and so is an action's input however it was sent. A flag
    /// of `corvid act` is an action's input, which is the body of the call
    /// when the command sends it to a server.
    pub fn part(self) -> &'static str {
        match self {
            Sent::Path => "path",
            Sent::Query => "query",
            Sent::Body | Sent::Form | Sent::ActionJson | Sent::ActionParameter | Sent::ActionForm | Sent::Flag => "body",
        }
    }

    /// The word a sentence about request text names this part of a request
    /// with: ``query param `page` ``, ``form param `seats` ``. Only a
    /// query's, a form's and a flag's word is written in an answer today.
    pub fn word(self) -> &'static str {
        match self {
            Sent::Path => "path",
            Sent::Query => "query",
            Sent::Body | Sent::ActionJson | Sent::ActionParameter => "body",
            Sent::Form | Sent::ActionForm => "form",
            Sent::Flag => "flag",
        }
    }
}

/// Which rules refused the values of one request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WhichRules {
    /// At least one value was refused while it was read: it is not of its
    /// type, or a built-in rule (`between(1, 6)`, `not_blank`) refuses it.
    /// A rule of the program's own may have refused another.
    BuiltIn,
    /// Every value read as its type, and only rules of the program's own
    /// (a `where` that names a calc) refused.
    OnlyOwn,
}

/// The `error` code that answers a refused input today, from where it was
/// sent and which rules refused it. The one copy of this table:
///
/// | Sent                    | [`WhichRules::BuiltIn`] | [`WhichRules::OnlyOwn`] |
/// | ----------------------- | ----------------------- | ----------------------- |
/// | [`Sent::Path`]          | `invalid_path_param`    | `invalid_path_param`    |
/// | [`Sent::Query`]         | `invalid_query`         | `invalid_query`         |
/// | [`Sent::Body`]          | `invalid_body`          | `invalid_body`          |
/// | [`Sent::Form`]          | `invalid_form`          | `invalid_form`          |
/// | [`Sent::ActionJson`]    | `invalid_body`          | `invalid_input`         |
/// | [`Sent::ActionParameter`] | `invalid_input`       | `invalid_input`         |
/// | [`Sent::ActionForm`]    | `invalid_form`          | `invalid_form`          |
/// | [`Sent::Flag`]          | `invalid_form`          | `invalid_form`          |
///
/// The one row whose columns differ is the flip the proposal removes: an
/// action that takes one record answers `invalid_input` when only a rule
/// of the program's own refuses, and `invalid_body` as soon as anything is
/// refused while the record is read. A path value is held to no rule of
/// the program's own today, and a flag's refusal is printed by `corvid
/// act`, never answered over HTTP; each has the code its neighbour has.
///
/// An action's JSON input that is no object, or that names a field which
/// is no parameter, is [`Sent::ActionParameter`]: `invalid_input`.
pub fn error_code(sent: Sent, rules: WhichRules) -> &'static str {
    match (sent, rules) {
        (Sent::Path, _) => "invalid_path_param",
        (Sent::Query, _) => "invalid_query",
        (Sent::Body, _) => "invalid_body",
        (Sent::Form | Sent::ActionForm | Sent::Flag, _) => "invalid_form",
        (Sent::ActionJson, WhichRules::BuiltIn) => "invalid_body",
        (Sent::ActionJson, WhichRules::OnlyOwn) => "invalid_input",
        (Sent::ActionParameter, _) => "invalid_input",
    }
}

/// What refused a value, with what each kind of refusal says today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusedBy {
    /// The JSON decoder: the value is not of its type, or a built-in rule
    /// refuses it. `expected` and `found` are the decoder's own words
    /// (`a number between 1 and 6`; `0`, `a string`, `no value ...`), and
    /// `rule` what refused it as the source writes it, when that is not
    /// simply the expected type.
    Decoder { expected: String, found: String, rule: Option<String> },
    /// A rule of the program's own: the calc `name` on the field `slot`
    /// (`Order.sku`, by its declaring type), the author's `words` from
    /// `else "..."`, and the value as public JSON text, a `Secret` redacted.
    OwnRule { slot: String, name: String, words: Option<String>, found: String },
    /// Request text with nothing sent under a required name. `rule` is the
    /// field's type.
    MissingText { rule: String },
    /// Request text that is not a value of its type or of its rule.
    /// `problem` says so without the field's name (`` `0` is not a number
    /// between 1 and 6 ``); `text` is what was sent, or what a rule
    /// measured for a list (`a list of 3 items`); `rule` is the rule as the
    /// source writes it, or the type.
    Text { problem: String, text: Option<String>, rule: String },
    /// Request text refused in a sentence that names the field itself
    /// (``query param `tag` is given 2 times, but holds one value``).
    TextAsSaid { sentence: String, text: Option<String>, rule: String },
}

/// One refused value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// Where the value sits in what was sent (`date`, `lines[0].quantity`);
    /// for request text, the field's name. When [`Refused::under`] is set,
    /// the place within that parameter.
    pub path: String,
    /// The parameter the value sits in, when it is one of an action's
    /// several and the decoder refused it.
    pub under: Option<String>,
    pub sent: Sent,
    pub by: RefusedBy,
    /// What was sent there, as JSON, when it may be shown back: a number is
    /// a number, text is text, and a form's or a query's value is the text
    /// that was typed. `None` when nothing was sent and when the value is
    /// or can hold a `Secret`. Each constructor sets it from what it is
    /// given; [`Refused::value_shown`] is what an entry writes.
    pub value: Option<Value>,
    /// What a page calls the field: its `shown as`, when whoever made this
    /// refusal held the field and it has one. `None` otherwise, and
    /// [`Refused::label`] then makes the label from the field's name, as a
    /// form does for a field with no `shown as`.
    pub label: Option<String>,
}

/// The most characters of JSON an entry's `value` has. A longer value is
/// left out: an answer does not send a large body back to its sender.
pub const LONGEST_VALUE_SHOWN: usize = 200;

/// The key of an entry that carries what was sent. It is the one key an
/// entry may leave out, and the one whose value is any JSON.
pub const VALUE_KEY: &str = "value";

impl Refused {
    /// A value the JSON decoder refused at `path`. It carries no value;
    /// [`Refused::of_value`] says what was sent.
    pub fn by_decoder(sent: Sent, path: impl Into<String>, expected: impl Into<String>, found: impl Into<String>, rule: Option<&str>) -> Self {
        let by = RefusedBy::Decoder { expected: expected.into(), found: found.into(), rule: rule.map(str::to_string) };
        Self { path: path.into(), under: None, sent, by, value: None, label: None }
    }

    /// The first refusal `error` carries, with the value the decoder says
    /// was sent there and the label it gave the field.
    pub fn from_decoder(sent: Sent, error: &JsonDecodeError) -> Self {
        Self { path: error.path.clone(), under: None, sent, by: error.refused_by(), value: error.value.clone(), label: error.label.clone() }
    }

    /// This refusal, of a field a page calls `label`: its `shown as`, or
    /// `None` when it has none or the field is not in hand, which leaves
    /// the label to be made from the field's name ([`Refused::label`]).
    pub fn shown_as(mut self, label: Option<&str>) -> Self {
        self.label = label.map(str::to_string);
        self
    }

    /// This refusal, of `value`, the JSON that was sent there. Only for a
    /// value that may be shown back: never one that is or can hold a
    /// `Secret`.
    pub fn of_value(mut self, value: Value) -> Self {
        self.value = Some(value);
        self
    }

    /// Every refusal `error` carries, the first first.
    pub fn every_from_decoder(sent: Sent, error: &JsonDecodeError) -> Vec<Self> {
        error.refusals().map(|one| Self::from_decoder(sent, one)).collect()
    }

    /// This refusal, of a value inside `parameter`, one of an action's
    /// several.
    pub fn under(mut self, parameter: impl Into<String>) -> Self {
        self.under = Some(parameter.into());
        self
    }

    /// A value at `path` that the calc `name` refused, the rule of the
    /// field `slot`. `found` is the value as public JSON text, a `Secret`
    /// in it already replaced by [`crate::REDACTED_SECRET`], and the value
    /// carried is that JSON. A value that is the marker alone is a
    /// `Secret` field, and is not carried; nor is text that is not JSON.
    pub fn by_own_rule(sent: Sent, path: impl Into<String>, slot: impl Into<String>, name: impl Into<String>, words: Option<&str>, found: impl Into<String>) -> Self {
        let found = found.into();
        let value = serde_json::from_str::<Value>(&found).ok().filter(|value| value.as_str() != Some(crate::REDACTED_SECRET));
        let by = RefusedBy::OwnRule { slot: slot.into(), name: name.into(), words: words.map(str::to_string), found };
        Self { path: path.into(), under: None, sent, by, value, label: None }
    }

    /// Request text with nothing sent under the required `name`, whose
    /// type is `rule`.
    pub fn missing_text(sent: Sent, name: impl Into<String>, rule: impl Into<String>) -> Self {
        Self { path: name.into(), under: None, sent, by: RefusedBy::MissingText { rule: rule.into() }, value: None, label: None }
    }

    /// Request text under `name` that is not a value of its type or rule:
    /// `problem` without the field's name, the `text` that was sent or
    /// measured, and `rule`. It carries no value, since `text` may be a
    /// measure; [`Refused::of_value`] says what was sent.
    pub fn text(sent: Sent, name: impl Into<String>, problem: impl Into<String>, text: Option<&str>, rule: impl Into<String>) -> Self {
        let by = RefusedBy::Text { problem: problem.into(), text: text.map(str::to_string), rule: rule.into() };
        Self { path: name.into(), under: None, sent, by, value: None, label: None }
    }

    /// Request text under `name` that the field's `where` rule refused,
    /// `error` being the rule's refusal and `raw` the one text sent (`None`
    /// for a list, which the rule measures as a whole). What was found is
    /// that text, or what the rule measured: "a list of 3 items", never
    /// one item. The value carried is the text as it was typed, or for a
    /// list the items the rule measured, as the JSON they were read into
    /// (`error`'s own value).
    ///
    /// `label` is the field's `shown as`, from a caller that holds the
    /// field. When it gives none, the label is the one the rule's check
    /// gave `error`, which held the field too.
    pub fn text_by_rule(sent: Sent, name: impl Into<String>, raw: Option<&str>, error: &JsonDecodeError, label: Option<&str>) -> Self {
        let problem = crate::request_text::decoded_text_refused(raw, error);
        let rule = error.rule.as_deref().unwrap_or(&error.expected);
        let mut refused = Self::text(sent, name, problem, Some(raw.unwrap_or(&error.found)), rule);
        refused.value = match raw {
            Some(typed) => Some(Value::String(typed.to_string())),
            None => error.value.clone(),
        };
        refused.label = label.map(str::to_string).or_else(|| error.label.clone());
        refused
    }

    /// Request text under `name` refused in `sentence`, one of the
    /// sentences [`crate::request_text`] words for the field: nothing sent
    /// ([`Refused::missing_text`]), a problem after the field's name
    /// ([`Refused::text`]), or a sentence of its own. For a reader that has
    /// only the sentence; one that knows which it is calls that
    /// constructor.
    ///
    /// The value carried is `text`, the text that was typed, when one was.
    /// `label` is the field's `shown as`, from a caller that holds the
    /// field; `None` leaves the label to be made from `name`.
    pub fn text_as_said(sent: Sent, name: &str, sentence: &str, text: Option<&str>, rule: &str, label: Option<&str>) -> Self {
        let by = text_refusal(sent.word(), name, sentence, text, rule);
        let value = match by {
            RefusedBy::MissingText { .. } => None,
            _ => text.map(|typed| Value::String(typed.to_string())),
        };
        Self { path: name.to_string(), under: None, sent, by, value, label: label.map(str::to_string) }
    }

    /// What a page calls the field: its `shown as` when this refusal was
    /// given one, or else the label a form draws from the field's name,
    /// which is the last name of the path (`lines[0].quantity` is
    /// "Quantity", and an item of a list, `days[1]`, has the list's:
    /// "Days"). Empty when the whole of that part of the request is
    /// refused, which names no field.
    pub fn label(&self) -> String {
        self.label.clone().unwrap_or_else(|| corvid_ir::readable_label::label_of_path(&self.place()))
    }

    /// Where the value sits in everything that was sent: its path, under
    /// its parameter when it has one.
    pub fn place(&self) -> String {
        match &self.under {
            Some(parameter) => crate::path_under(parameter, &self.path),
            None => self.path.clone(),
        }
    }

    /// What is wrong, without the field's name, for a page to put beside
    /// the field.
    pub fn message(&self) -> String {
        message_of(&self.by)
    }

    /// What was found there, in the encoding this kind of refusal has
    /// today.
    pub fn found(&self) -> &str {
        found_of(&self.by)
    }

    /// What refused the value, as the source writes it.
    pub fn rule(&self) -> &str {
        rule_of(&self.by)
    }

    /// Whether nothing was sent there: a required field left out. It is
    /// `true` exactly where [`Refused::found`] says `nothing` for that
    /// reason, and never because text that reads "nothing" was sent.
    pub fn missing(&self) -> bool {
        match &self.by {
            RefusedBy::Decoder { found, .. } => nothing_sent(found),
            RefusedBy::OwnRule { .. } => false,
            RefusedBy::MissingText { .. } => true,
            RefusedBy::Text { text, .. } | RefusedBy::TextAsSaid { text, .. } => text.is_none(),
        }
    }

    /// This refusal as one line: what `detail` says when it is the first.
    pub fn sentence(&self) -> String {
        match &self.by {
            RefusedBy::Decoder { expected, found, .. } => {
                let located = JsonDecodeError::new(&self.path, expected.clone(), found.clone()).message();
                match &self.under {
                    Some(parameter) => format!("parameter `{parameter}`: {located}"),
                    None => located,
                }
            }
            RefusedBy::OwnRule { slot, name, words, found } => own_rule_sentence(slot, name, words.as_deref(), found),
            RefusedBy::MissingText { .. } => missing_text_sentence(self.sent.word(), &self.path),
            RefusedBy::Text { problem, .. } => crate::request_text::field_text_refused(self.sent.word(), &self.path, problem),
            RefusedBy::TextAsSaid { sentence, .. } => sentence.clone(),
        }
    }

    /// What an entry shows of the value that was sent: the value carried,
    /// unless nothing was sent there or it is longer than
    /// [`LONGEST_VALUE_SHOWN`] characters of JSON.
    pub fn value_shown(&self) -> Option<&Value> {
        let value = self.value.as_ref().filter(|_| !self.missing())?;
        (value.to_string().chars().count() <= LONGEST_VALUE_SHOWN).then_some(value)
    }

    /// This refusal as an entry of an answer's `refused` list:
    /// `{path, in, message, found, rule, missing}` and `value`, whichever
    /// rule refused the value. `in` is the part of the request the value
    /// was sent in ([`Sent::part`]), `missing` whether nothing was sent
    /// there ([`Refused::missing`]), and `value` what was sent, left out
    /// when it is not shown ([`Refused::value_shown`]). `label` is what a
    /// page calls the field ([`Refused::label`]).
    pub fn entry(&self) -> Value {
        let mut entry = json!({
            "path": self.place(),
            "in": self.sent.part(),
            "label": self.label(),
            "message": self.message(),
            "found": self.found(),
            "rule": self.rule(),
            "missing": self.missing(),
        });
        if let Some(value) = self.value_shown() {
            entry[VALUE_KEY] = value.clone();
        }
        entry
    }
}

/// The sentence a refusal by a rule of the program's own is reported
/// with: the author's words and the value, or that the value does not
/// satisfy the rule.
fn own_rule_sentence(slot: &str, name: &str, words: Option<&str>, found: &str) -> String {
    let (before, after) = corvid_ast::calc_rule_refusal(slot, name, words);
    format!("{before}{found}{after}")
}

/// The sentence for a required field of request text that was not sent.
pub(crate) fn missing_text_sentence(source: &str, name: &str) -> String {
    format!("missing {source} param `{name}`")
}

/// Which refusal `sentence` is, for the field `name` of request text from
/// `source`. The one place a sentence about request text is read back.
fn text_refusal(source: &str, name: &str, sentence: &str, text: Option<&str>, rule: &str) -> RefusedBy {
    if sentence == missing_text_sentence(source, name) {
        return RefusedBy::MissingText { rule: rule.to_string() };
    }
    let text = text.map(str::to_string);
    match sentence.strip_prefix(&crate::request_text::field_text_refused(source, name, "")) {
        Some(problem) => RefusedBy::Text { problem: problem.to_string(), text, rule: rule.to_string() },
        None => RefusedBy::TextAsSaid { sentence: sentence.to_string(), text, rule: rule.to_string() },
    }
}

/// A decoder's refusal of a value that was not sent.
fn nothing_sent(found: &str) -> bool {
    found.starts_with(crate::decode::NOTHING_SENT)
}

fn message_of(by: &RefusedBy) -> String {
    match by {
        RefusedBy::Decoder { found, .. } if nothing_sent(found) => "is required".to_string(),
        RefusedBy::Decoder { expected, .. } => format!("must be {expected}"),
        RefusedBy::OwnRule { name, words, .. } => words.clone().unwrap_or_else(|| format!("must satisfy `{name}`")),
        RefusedBy::MissingText { .. } => "is required".to_string(),
        RefusedBy::Text { problem, .. } => problem.clone(),
        RefusedBy::TextAsSaid { sentence, .. } => sentence.clone(),
    }
}

fn found_of(by: &RefusedBy) -> &str {
    match by {
        RefusedBy::Decoder { found, .. } if nothing_sent(found) => "nothing",
        RefusedBy::Decoder { found, .. } | RefusedBy::OwnRule { found, .. } => found,
        RefusedBy::MissingText { .. } => "nothing",
        RefusedBy::Text { text, .. } | RefusedBy::TextAsSaid { text, .. } => text.as_deref().unwrap_or("nothing"),
    }
}

fn rule_of(by: &RefusedBy) -> &str {
    match by {
        RefusedBy::Decoder { expected, rule, .. } => rule.as_deref().unwrap_or(expected),
        RefusedBy::OwnRule { name, .. } => name,
        RefusedBy::MissingText { rule } | RefusedBy::Text { rule, .. } | RefusedBy::TextAsSaid { rule, .. } => rule,
    }
}

/// What the keys beside an answer's `refused` list say.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Beside {
    /// The first entry, in the keys its kind of refusal has.
    First,
    /// The first entry, with this sentence for `detail` and no other key.
    FirstSaid(String),
    /// This sentence about the request as a whole, whatever the list holds.
    Whole(String),
}

/// A refused input: every refused value, and the answer that says so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusedInput {
    error: String,
    refused: Vec<Refused>,
    beside: Beside,
}

impl RefusedInput {
    /// The refusal of `refused`, the values in the order what was sent is
    /// read, under today's `error` code ([`error_code`]). The keys beside
    /// the list describe the first. `None` when nothing was refused.
    pub fn new(error: impl Into<String>, refused: Vec<Refused>) -> Option<Self> {
        (!refused.is_empty()).then(|| Self { error: error.into(), refused, beside: Beside::First })
    }

    /// The decoder's refusal of what was `sent`: every value `error`
    /// carries, the first first.
    pub fn from_decoder(error: impl Into<String>, sent: Sent, refused: &JsonDecodeError) -> Self {
        Self { error: error.into(), refused: Refused::every_from_decoder(sent, refused), beside: Beside::First }
    }

    /// A refusal of the request as a whole, which names no value: text
    /// that is not form data, an input that is no object.
    pub fn whole(error: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { error: error.into(), refused: Vec::new(), beside: Beside::Whole(detail.into()) }
    }

    /// This refusal with `detail` in place of the first entry's own
    /// sentence: a form names a field by its `shown as` label. A refusal
    /// of the whole request is left as it is.
    pub fn said(mut self, detail: impl Into<String>) -> Self {
        if !matches!(self.beside, Beside::Whole(_)) {
            self.beside = Beside::FirstSaid(detail.into());
        }
        self
    }

    /// Today's `error` code.
    pub fn error(&self) -> &str {
        &self.error
    }

    /// Every refused value, in the order what was sent is read.
    pub fn refused(&self) -> &[Refused] {
        &self.refused
    }

    /// The one line: `detail`.
    pub fn detail(&self) -> String {
        match &self.beside {
            Beside::First => self.refused.first().map(Refused::sentence).unwrap_or_default(),
            Beside::FirstSaid(detail) | Beside::Whole(detail) => detail.clone(),
        }
    }

    /// Put each value a calc rule refused among these, where the order
    /// what was sent is read puts it ([`crate::calc_rule_answers::AlsoRefused`]).
    /// When one is now the first, the keys beside the list describe it.
    pub(crate) fn place_among(&mut self, place: impl FnOnce(&mut Vec<Refused>) -> bool) {
        if place(&mut self.refused) {
            self.beside = Beside::First;
        }
    }

    /// The body that answers this refusal with `400`.
    ///
    /// `error`, `detail` and `refused` (left out when no value is named)
    /// are always written. The other keys beside the list describe the
    /// first entry, and depend on what refused it: `path`, `expected` and
    /// `found` for the decoder, with `parameter` for one of an action's
    /// several; `field`, `rule` and `message` for a rule of the program's
    /// own; none for request text.
    pub fn to_json(&self) -> Value {
        let mut body = json!({ "error": self.error, "detail": self.detail() });
        if !self.refused.is_empty() {
            body["refused"] = Value::Array(self.refused.iter().map(Refused::entry).collect());
        }
        let (Beside::First, Some(first)) = (&self.beside, self.refused.first()) else { return body };
        match &first.by {
            RefusedBy::Decoder { expected, found, .. } => {
                body["path"] = json!(first.path);
                body["expected"] = json!(expected);
                body["found"] = json!(found);
                if let Some(parameter) = &first.under {
                    body["parameter"] = json!(parameter);
                }
            }
            RefusedBy::OwnRule { slot, name, words, .. } => {
                body["field"] = json!(slot);
                body["rule"] = json!(name);
                if let Some(words) = words {
                    body["message"] = json!(words);
                }
            }
            RefusedBy::MissingText { .. } | RefusedBy::Text { .. } | RefusedBy::TextAsSaid { .. } => {}
        }
        body
    }
}

impl std::fmt::Display for RefusedInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action_input_refusals as refusals;
    use crate::calc_rule_answers::{rules_refused_input, AlsoRefused, RefusedByRule};

    /// The decoder's refusals of the workshop's sign-up: `seats` out of
    /// range, and `name` not sent.
    fn decoders() -> JsonDecodeError {
        let mut seats = JsonDecodeError::new("seats", "a number between 1 and 6", "0").by_rule("between(1, 6)").of_value(&json!(0));
        seats.also.push(JsonDecodeError::new("name", "String", "no value (the field is absent)"));
        seats
    }

    fn date(sent: Sent, words: Option<&str>) -> Refused {
        Refused::by_own_rule(sent, "date", "NewSignUp.date", "is_workshop_date", words, "\"tomorrow\"")
    }

    fn date_by_rule(words: Option<&str>) -> RefusedByRule {
        RefusedByRule {
            path: "date".into(),
            slot: "NewSignUp.date".into(),
            rule: "is_workshop_date".into(),
            message: words.map(Into::into),
            found: "\"tomorrow\"".into(),
            label: None,
        }
    }

    const WORDS: &str = "Write the date as 2027-03-13.";

    /// Each shape answered today: its name, the refusal, and the body
    /// written out as it is sent, keys in the order `serde_json` writes
    /// them.
    fn shapes() -> Vec<(&'static str, RefusedInput, &'static str)> {
        let seats_text = || Refused::text(Sent::Form, "seats", "`0` is not a number between 1 and 6", Some("0"), "between(1, 6)").of_value(json!("0"));
        vec![
            (
                "a route's body the decoder refuses",
                RefusedInput::new("invalid_body", Refused::every_from_decoder(Sent::Body, &decoders())).unwrap(),
                r#"{"detail":"at `seats`: expected a number between 1 and 6, found 0","error":"invalid_body","expected":"a number between 1 and 6","found":"0","path":"seats","refused":[{"found":"0","in":"body","label":"Seats","message":"must be a number between 1 and 6","missing":false,"path":"seats","rule":"between(1, 6)","value":0},{"found":"nothing","in":"body","label":"Name","message":"is required","missing":true,"path":"name","rule":"String"}]}"#,
            ),
            (
                "a body that is not of its type at the top",
                RefusedInput::new("invalid_body", vec![Refused::by_decoder(Sent::Body, "", "NewSignUp", "a string", None)]).unwrap(),
                r#"{"detail":"expected NewSignUp, found a string","error":"invalid_body","expected":"NewSignUp","found":"a string","path":"","refused":[{"found":"a string","in":"body","label":"","message":"must be NewSignUp","missing":false,"path":"","rule":"NewSignUp"}]}"#,
            ),
            (
                "one of an action's several parameters",
                RefusedInput::new(
                    "invalid_input",
                    vec![
                        Refused::by_decoder(Sent::ActionParameter, "pairs", "Int", "a string", None).under("order"),
                        Refused::by_decoder(Sent::ActionParameter, "[1]", "Int", "a string", None).under("order"),
                        Refused::by_decoder(Sent::ActionParameter, "", "Int", "no value", None).under("limit"),
                    ],
                )
                .unwrap(),
                r#"{"detail":"parameter `order`: at `pairs`: expected Int, found a string","error":"invalid_input","expected":"Int","found":"a string","parameter":"order","path":"pairs","refused":[{"found":"a string","in":"body","label":"Pairs","message":"must be Int","missing":false,"path":"order.pairs","rule":"Int"},{"found":"a string","in":"body","label":"Order","message":"must be Int","missing":false,"path":"order[1]","rule":"Int"},{"found":"nothing","in":"body","label":"Limit","message":"is required","missing":true,"path":"limit","rule":"Int"}]}"#,
            ),
            (
                "a rule of the program's own, with the author's words",
                RefusedInput::new("invalid_input", vec![date(Sent::ActionJson, Some(WORDS))]).unwrap(),
                r#"{"detail":"`NewSignUp.date`: Write the date as 2027-03-13. (this value is \"tomorrow\", which `is_workshop_date` refuses)","error":"invalid_input","field":"NewSignUp.date","message":"Write the date as 2027-03-13.","refused":[{"found":"\"tomorrow\"","in":"body","label":"Date","message":"Write the date as 2027-03-13.","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"}],"rule":"is_workshop_date"}"#,
            ),
            (
                "a rule of the program's own, without words",
                RefusedInput::new("invalid_query", vec![date(Sent::Query, None)]).unwrap(),
                r#"{"detail":"`NewSignUp.date` must satisfy `is_workshop_date`, and this value does not: \"tomorrow\"","error":"invalid_query","field":"NewSignUp.date","refused":[{"found":"\"tomorrow\"","in":"query","label":"Date","message":"must satisfy `is_workshop_date`","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"}],"rule":"is_workshop_date"}"#,
            ),
            (
                "both kinds, the rule of the program's own first",
                {
                    let mut input = RefusedInput::new("invalid_body", Refused::every_from_decoder(Sent::ActionJson, &decoders())).unwrap();
                    let mut also = AlsoRefused::default();
                    also.push(0, date_by_rule(Some(WORDS)));
                    also.add_to_input(Sent::ActionJson, &mut input);
                    input
                },
                r#"{"detail":"`NewSignUp.date`: Write the date as 2027-03-13. (this value is \"tomorrow\", which `is_workshop_date` refuses)","error":"invalid_body","field":"NewSignUp.date","message":"Write the date as 2027-03-13.","refused":[{"found":"\"tomorrow\"","in":"body","label":"Date","message":"Write the date as 2027-03-13.","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"},{"found":"0","in":"body","label":"Seats","message":"must be a number between 1 and 6","missing":false,"path":"seats","rule":"between(1, 6)","value":0},{"found":"nothing","in":"body","label":"Name","message":"is required","missing":true,"path":"name","rule":"String"}],"rule":"is_workshop_date"}"#,
            ),
            (
                "both kinds, the decoder's first",
                {
                    let mut input = RefusedInput::new("invalid_body", Refused::every_from_decoder(Sent::Body, &decoders())).unwrap();
                    let mut also = AlsoRefused::default();
                    also.push(1, date_by_rule(None));
                    also.add_to_input(Sent::Body, &mut input);
                    input
                },
                r#"{"detail":"at `seats`: expected a number between 1 and 6, found 0","error":"invalid_body","expected":"a number between 1 and 6","found":"0","path":"seats","refused":[{"found":"0","in":"body","label":"Seats","message":"must be a number between 1 and 6","missing":false,"path":"seats","rule":"between(1, 6)","value":0},{"found":"\"tomorrow\"","in":"body","label":"Date","message":"must satisfy `is_workshop_date`","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"},{"found":"nothing","in":"body","label":"Name","message":"is required","missing":true,"path":"name","rule":"String"}]}"#,
            ),
            (
                "a form's fields, in the sentence request text has",
                RefusedInput::new(
                    "invalid_form",
                    vec![
                        seats_text(),
                        Refused::missing_text(Sent::Form, "name", "String"),
                        Refused::text_as_said(Sent::Form, "tag", "form param `tag` is given 2 times, but holds one value", Some("a"), "Option<String>", None),
                        Refused::text(Sent::Form, "tags", "a list of 3 items is not a list of 1 to 2 items", Some("a list of 3 items"), "len_between(1, 2)")
                            .of_value(json!(["a", "b", "c"])),
                    ],
                )
                .unwrap(),
                r#"{"detail":"form param `seats`: `0` is not a number between 1 and 6","error":"invalid_form","refused":[{"found":"0","in":"body","label":"Seats","message":"`0` is not a number between 1 and 6","missing":false,"path":"seats","rule":"between(1, 6)","value":"0"},{"found":"nothing","in":"body","label":"Name","message":"is required","missing":true,"path":"name","rule":"String"},{"found":"a","in":"body","label":"Tag","message":"form param `tag` is given 2 times, but holds one value","missing":false,"path":"tag","rule":"Option<String>","value":"a"},{"found":"a list of 3 items","in":"body","label":"Tags","message":"a list of 3 items is not a list of 1 to 2 items","missing":false,"path":"tags","rule":"len_between(1, 2)","value":["a","b","c"]}]}"#,
            ),
            (
                "a query's missing field",
                RefusedInput::new("invalid_query", vec![Refused::missing_text(Sent::Query, "seats", "Int")]).unwrap(),
                r#"{"detail":"missing query param `seats`","error":"invalid_query","refused":[{"found":"nothing","in":"query","label":"Seats","message":"is required","missing":true,"path":"seats","rule":"Int"}]}"#,
            ),
            (
                "a form's field named by its label",
                RefusedInput::new("invalid_form", vec![seats_text()]).unwrap().said("Seats must be a number between 1 and 6."),
                r#"{"detail":"Seats must be a number between 1 and 6.","error":"invalid_form","refused":[{"found":"0","in":"body","label":"Seats","message":"`0` is not a number between 1 and 6","missing":false,"path":"seats","rule":"between(1, 6)","value":"0"}]}"#,
            ),
            (
                "a form's field, a rule of the program's own first",
                {
                    let mut input = RefusedInput::new("invalid_form", vec![seats_text()]).unwrap().said("Seats must be a number between 1 and 6.");
                    let mut also = AlsoRefused::default();
                    also.push(0, date_by_rule(Some(WORDS)));
                    also.add_to_input(Sent::Form, &mut input);
                    input
                },
                r#"{"detail":"`NewSignUp.date`: Write the date as 2027-03-13. (this value is \"tomorrow\", which `is_workshop_date` refuses)","error":"invalid_form","field":"NewSignUp.date","message":"Write the date as 2027-03-13.","refused":[{"found":"\"tomorrow\"","in":"body","label":"Date","message":"Write the date as 2027-03-13.","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"},{"found":"0","in":"body","label":"Seats","message":"`0` is not a number between 1 and 6","missing":false,"path":"seats","rule":"between(1, 6)","value":"0"}],"rule":"is_workshop_date"}"#,
            ),
            (
                "the whole request, naming no value",
                RefusedInput::whole("invalid_input", "the input is a JSON object with one field per parameter"),
                r#"{"detail":"the input is a JSON object with one field per parameter","error":"invalid_input"}"#,
            ),
            (
                "the whole request, with what a rule refused beside it",
                {
                    let mut input = RefusedInput::whole("invalid_form", "form body is not form data");
                    let mut also = AlsoRefused::default();
                    also.push(0, date_by_rule(None));
                    also.add_to_input(Sent::Form, &mut input);
                    input
                },
                r#"{"detail":"form body is not form data","error":"invalid_form","refused":[{"found":"\"tomorrow\"","in":"body","label":"Date","message":"must satisfy `is_workshop_date`","missing":false,"path":"date","rule":"is_workshop_date","value":"tomorrow"}]}"#,
            ),
        ]
    }

    #[test]
    fn to_json_writes_todays_bytes_for_every_shape() {
        for (shape, input, bytes) in shapes() {
            assert_eq!(serde_json::to_string(&input.to_json()).unwrap(), bytes, "{shape}");
        }
    }

    /// What both servers build a refusal with answers the same bytes,
    /// shape for shape: the refusals `action_input_refusals` and
    /// `calc_rule_answers` make, and request text read from a sentence or
    /// from a rule's refusal.
    #[test]
    fn what_both_servers_build_a_refusal_with_answers_the_same_bytes() {
        let said = |input: RefusedInput| serde_json::to_string(&input.to_json()).unwrap();
        let expected: std::collections::HashMap<_, _> = shapes().into_iter().map(|(shape, _, bytes)| (shape, bytes)).collect();
        let decoders = decoders();

        assert_eq!(said(refusals::body_refused(&decoders)), expected["a route's body the decoder refuses"]);
        assert_eq!(said(refusals::whole_input_refusal(&decoders)), expected["a route's body the decoder refuses"]);
        assert_eq!(
            said(refusals::body_refused(&JsonDecodeError::new("", "NewSignUp", "a string"))),
            expected["a body that is not of its type at the top"]
        );

        let order = {
            let mut order = JsonDecodeError::new("pairs", "Int", "a string");
            order.also.push(JsonDecodeError::new("[1]", "Int", "a string"));
            order
        };
        let limit = JsonDecodeError::new("", "Int", "no value");
        let mut every = refusals::parameter_refusals("order", &order);
        every.extend(refusals::parameter_refusals("limit", &limit));
        assert_eq!(said(RefusedInput::new("invalid_input", every).unwrap()), expected["one of an action's several parameters"]);

        assert_eq!(
            said(rules_refused_input("invalid_input", Sent::ActionJson, &[date_by_rule(Some(WORDS))]).unwrap()),
            expected["a rule of the program's own, with the author's words"]
        );
        assert_eq!(
            said(rules_refused_input("invalid_query", Sent::Query, &[date_by_rule(None)]).unwrap()),
            expected["a rule of the program's own, without words"]
        );

        let seats = JsonDecodeError::new("seats", "a number between 1 and 6", "0").by_rule("between(1, 6)");
        let tags = JsonDecodeError::new("tags", "a list of 1 to 2 items", "a list of 3 items").by_rule("len_between(1, 2)").of_value(&json!(["a", "b", "c"]));
        let fields = vec![
            Refused::text_by_rule(Sent::Form, "seats", Some("0"), &seats, None),
            Refused::text_as_said(Sent::Form, "name", "missing form param `name`", None, "String", None),
            Refused::text_as_said(Sent::Form, "tag", "form param `tag` is given 2 times, but holds one value", Some("a"), "Option<String>", None),
            Refused::text_by_rule(Sent::Form, "tags", None, &tags, None),
        ];
        assert_eq!(said(RefusedInput::new("invalid_form", fields).unwrap()), expected["a form's fields, in the sentence request text has"]);

        assert_eq!(said(refusals::input_not_an_object()), expected["the whole request, naming no value"]);
    }

    #[test]
    fn the_error_code_is_todays_for_every_way_of_arriving() {
        use Sent::*;
        use WhichRules::*;
        let table = [
            (Path, BuiltIn, "invalid_path_param"),
            (Path, OnlyOwn, "invalid_path_param"),
            (Query, BuiltIn, "invalid_query"),
            (Query, OnlyOwn, "invalid_query"),
            (Body, BuiltIn, "invalid_body"),
            (Body, OnlyOwn, "invalid_body"),
            (Form, BuiltIn, "invalid_form"),
            (Form, OnlyOwn, "invalid_form"),
            (ActionJson, BuiltIn, "invalid_body"),
            (ActionJson, OnlyOwn, "invalid_input"),
            (ActionParameter, BuiltIn, "invalid_input"),
            (ActionParameter, OnlyOwn, "invalid_input"),
            (ActionForm, BuiltIn, "invalid_form"),
            (ActionForm, OnlyOwn, "invalid_form"),
            (Flag, BuiltIn, "invalid_form"),
            (Flag, OnlyOwn, "invalid_form"),
        ];
        assert_eq!(table.len(), Sent::ALL.len() * 2);
        for (sent, rules, code) in table {
            assert_eq!(error_code(sent, rules), code, "{sent:?} {rules:?}");
        }
        // The codes the refusals both servers build carry are the table's.
        let refused = JsonDecodeError::new("seats", "Int", "a string");
        assert_eq!(refusals::body_refused(&refused).error(), error_code(Body, BuiltIn));
        assert_eq!(refusals::whole_input_refusal(&refused).error(), error_code(ActionJson, BuiltIn));
        assert_eq!(refusals::input_not_an_object().error(), error_code(ActionParameter, BuiltIn));
        assert_eq!(refusals::no_such_parameter("sign_up", "seat").error(), error_code(ActionParameter, BuiltIn));
    }

    /// Every entry says which part of the request its value was sent in:
    /// `path`, `query` or `body`, whichever rule refused it. A form is a
    /// body, and so is an action's input however it was sent.
    #[test]
    fn an_entry_says_which_part_of_the_request_its_value_was_sent_in() {
        use Sent::*;
        let parts = [
            (Path, "path"),
            (Query, "query"),
            (Body, "body"),
            (Form, "body"),
            (ActionJson, "body"),
            (ActionParameter, "body"),
            (ActionForm, "body"),
            (Flag, "body"),
        ];
        assert_eq!(parts.len(), Sent::ALL.len());
        let seats = JsonDecodeError::new("seats", "a number between 1 and 6", "0").by_rule("between(1, 6)");
        for (sent, part) in parts {
            let every_kind = [
                Refused::from_decoder(sent, &seats),
                Refused::from_decoder(sent, &seats).under("order"),
                date(sent, Some(WORDS)),
                date_by_rule(None).refused(sent),
                Refused::missing_text(sent, "seats", "Int"),
                Refused::text_by_rule(sent, "seats", Some("0"), &seats, None),
                Refused::text_as_said(sent, "seats", "a sentence of its own", Some("0"), "Int", None),
            ];
            for refused in every_kind {
                assert_eq!(refused.entry()["in"], part, "{sent:?}: {refused:?}");
            }
        }
        // The value a rule refused beside the decoder's says where it was sent too.
        let mut input = RefusedInput::from_decoder("invalid_query", Query, &seats);
        let mut also = AlsoRefused::default();
        also.push(0, date_by_rule(None));
        also.add_to_input(Query, &mut input);
        let body = input.to_json();
        assert_eq!((body["refused"][0]["in"].as_str(), body["refused"][1]["in"].as_str()), (Some("query"), Some("query")), "{body}");
    }

    /// Every entry says whether anything was sent there: `missing` is
    /// `true` exactly where `found` says `nothing`, and `false` for a
    /// value that was sent and refused, however it was sent.
    #[test]
    fn an_entry_says_when_nothing_was_sent_there() {
        let seats = JsonDecodeError::new("seats", "a number between 1 and 6", "0").by_rule("between(1, 6)");
        let absent = JsonDecodeError::new("seats", "Int", "no value (the field is missing)");
        for sent in Sent::ALL {
            let nothing_sent = [
                Refused::from_decoder(sent, &absent),
                Refused::from_decoder(sent, &absent).under("order"),
                Refused::missing_text(sent, "seats", "Int"),
                Refused::text_as_said(sent, "seats", &missing_text_sentence(sent.word(), "seats"), None, "Int", None),
                Refused::text_as_said(sent, "seats", "a sentence of its own", None, "Int", None),
            ];
            for refused in nothing_sent {
                let entry = refused.entry();
                assert_eq!((entry["missing"].as_bool(), entry["found"].as_str()), (Some(true), Some("nothing")), "{sent:?}: {refused:?}");
            }
            let something_sent = [
                Refused::from_decoder(sent, &seats),
                date(sent, Some(WORDS)),
                date_by_rule(None).refused(sent),
                Refused::text_by_rule(sent, "seats", Some("0"), &seats, None),
                Refused::text_by_rule(sent, "seats", None, &seats, None),
                Refused::text_as_said(sent, "seats", "a sentence of its own", Some("0"), "Int", None),
                // Text that reads "nothing" was sent: it is not missing.
                Refused::text(sent, "seats", "`nothing` is not a whole number", Some("nothing"), "Int"),
            ];
            for refused in something_sent {
                assert_eq!(refused.entry()["missing"].as_bool(), Some(false), "{sent:?}: {refused:?}");
            }
        }
    }

    /// An entry carries what was sent as `value`, as JSON: a number is a
    /// number, text is text, a form's or a query's value is the text that
    /// was typed and its list the items read. It is left out when nothing
    /// was sent, when the value is a `Secret`, and when it is longer than
    /// 200 characters of JSON.
    #[test]
    fn an_entry_carries_the_value_that_was_sent() {
        let seats = JsonDecodeError::new("seats", "a number between 1 and 6", "0").by_rule("between(1, 6)").of_value(&json!(0));
        let absent = JsonDecodeError::new("seats", "Int", "no value (the field is missing)");
        let tags = JsonDecodeError::new("tags", "a list of 1 to 2 items", "a list of 3 items").by_rule("len_between(1, 2)").of_value(&json!(["a", "b", "c"]));
        let line = r#"{"key":"<redacted>","sku":"ab"}"#;
        for sent in Sent::ALL {
            let carried = [
                (Refused::from_decoder(sent, &seats), json!(0)),
                (Refused::from_decoder(sent, &seats).under("order"), json!(0)),
                (Refused::by_decoder(sent, "name", "String", "a number", None).of_value(json!(7)), json!(7)),
                (Refused::by_decoder(sent, "name", "String", "null", None).of_value(Value::Null), Value::Null),
                // A rule of the program's own: the value, not JSON inside text.
                (date(sent, Some(WORDS)), json!("tomorrow")),
                (date_by_rule(None).refused(sent), json!("tomorrow")),
                // A `Secret` inside a larger value is the marker it already was.
                (Refused::by_own_rule(sent, "line", "Order.line", "in_stock", None, line), json!({"key": "<redacted>", "sku": "ab"})),
                // Request text: the text as it was typed, and a list's items.
                (Refused::text_by_rule(sent, "seats", Some("0"), &seats, None), json!("0")),
                (Refused::text_by_rule(sent, "tags", None, &tags, None), json!(["a", "b", "c"])),
                (Refused::text_as_said(sent, "seats", "a sentence of its own", Some("two"), "Int", None), json!("two")),
                // Exactly 200 characters of JSON is shown.
                (Refused::by_decoder(sent, "note", "String", "a number", None).of_value(json!("x".repeat(198))), json!("x".repeat(198))),
            ];
            for (refused, value) in carried {
                assert_eq!(refused.entry().get("value"), Some(&value), "{sent:?}: {refused:?}");
            }
            let left_out = [
                // Nothing was sent, whatever the refusal was handed.
                Refused::from_decoder(sent, &absent),
                Refused::from_decoder(sent, &absent).of_value(json!(1)),
                Refused::missing_text(sent, "seats", "Int"),
                Refused::text_as_said(sent, "seats", &missing_text_sentence(sent.word(), "seats"), None, "Int", None),
                // A `Secret` a rule refused is the marker alone.
                Refused::by_own_rule(sent, "key", "Login.key", "strong", None, "\"<redacted>\""),
                // Found text that is not JSON says nothing of the value.
                Refused::by_own_rule(sent, "key", "Login.key", "strong", None, "not JSON"),
                // Built from parts with no value said: a measure is not a value.
                Refused::by_decoder(sent, "key", "a type with a JSON form (`Secret` has none)", "a string", None),
                Refused::text(sent, "tags", "a list of 3 items is not a list of 1 to 2 items", Some("a list of 3 items"), "len_between(1, 2)"),
                // 201 characters of JSON.
                Refused::by_decoder(sent, "note", "String", "a number", None).of_value(json!("x".repeat(199))),
            ];
            for refused in left_out {
                assert_eq!(refused.entry().get("value"), None, "{sent:?}: {refused:?}");
            }
        }
        assert_eq!(crate::REDACTED_SECRET, "<redacted>");
    }

    /// Every entry names its field as a page does, in `label`: the field's
    /// `shown as` when whoever made the refusal held it, or else the label
    /// a form draws from the name at the end of the path. The whole of a
    /// part of the request names no field, and its label is empty.
    #[test]
    fn an_entry_names_its_field_as_a_page_does() {
        let seats = JsonDecodeError::new("seats", "a number between 1 and 6", "0").by_rule("between(1, 6)");
        let shown = "How many seats";
        let labelled = seats.clone().in_field(shown);
        let by_rule = |label: Option<&str>| RefusedByRule { label: label.map(Into::into), ..date_by_rule(None) };
        for sent in Sent::ALL {
            let named = [
                // The `shown as`, from whoever held the field.
                (Refused::from_decoder(sent, &labelled), shown),
                (Refused::from_decoder(sent, &labelled).under("order"), shown),
                (by_rule(Some("Which Saturday")).refused(sent), "Which Saturday"),
                (Refused::text_as_said(sent, "seats", "a sentence of its own", Some("0"), "Int", Some(shown)), shown),
                (Refused::text_as_said(sent, "seats", &missing_text_sentence(sent.word(), "seats"), None, "Int", Some(shown)), shown),
                (Refused::text_by_rule(sent, "seats", Some("0"), &seats, Some(shown)), shown),
                // The rule's check held the field and named it; the caller gave no label.
                (Refused::text_by_rule(sent, "seats", Some("0"), &labelled, None), shown),
                (Refused::missing_text(sent, "seats", "Int").shown_as(Some(shown)), shown),
                // No `shown as` in hand: the label a form draws from the name.
                (Refused::from_decoder(sent, &seats), "Seats"),
                (by_rule(None).refused(sent), "Date"),
                (Refused::text_as_said(sent, "due_date", "a sentence of its own", Some("0"), "Int", None), "Due date"),
                (Refused::text_by_rule(sent, "seats", None, &seats, None), "Seats"),
                (Refused::missing_text(sent, "seats", "Int"), "Seats"),
                (Refused::text(sent, "seats", "`0` is not a whole number", Some("0"), "Int"), "Seats"),
                // The field at the end of the path; an item of a list has the list's.
                (Refused::by_decoder(sent, "lines[0].unit_price", "Int", "a string", None), "Unit price"),
                (Refused::by_decoder(sent, "days[1]", "Int", "a string", None), "Days"),
                // One of an action's several parameters is named as a field is.
                (Refused::by_decoder(sent, "", "Int", "a string", None).under("party_size"), "Party size"),
                // The whole of that part of the request names no field.
                (Refused::by_decoder(sent, "", "NewSignUp", "a string", None), ""),
            ];
            for (refused, label) in named {
                assert_eq!(refused.entry()["label"], label, "{sent:?}: {refused:?}");
            }
        }
        // A record deeper in names its own fields first; the field that holds it names the rest.
        let mut both = JsonDecodeError::new("who.name", "String", "a number").in_field("Your name");
        both.also.push(JsonDecodeError::new("who", "Login", "a string"));
        let both = both.in_field("Who");
        assert_eq!((both.label.as_deref(), both.also[0].label.as_deref()), (Some("Your name"), Some("Who")));
    }

    /// A list refused as a whole is found as what the rule measured, never
    /// as its first item; one text is found as it was sent.
    #[test]
    fn a_list_refused_as_a_whole_is_found_as_measured() {
        let list = JsonDecodeError::new("tags", "a list of 1 to 2 items", "a list of 3 items").by_rule("len_between(1, 2)");
        let refused = Refused::text_by_rule(Sent::Form, "tags", None, &list, None);
        assert_eq!(refused.sentence(), "form param `tags`: a list of 3 items is not a list of 1 to 2 items");
        assert_eq!(refused.found(), "a list of 3 items");
        assert_eq!(refused.rule(), "len_between(1, 2)");
        let one = JsonDecodeError::new("quantity", "a number between 1 and 10", "12").by_rule("between(1, 10)");
        let refused = Refused::text_by_rule(Sent::Form, "quantity", Some("12"), &one, None);
        assert_eq!((refused.found(), refused.message().as_str()), ("12", "`12` is not a number between 1 and 10"));
    }

    #[test]
    fn a_sentence_about_request_text_is_read_back_as_what_it_is() {
        let read = |sentence: &str, text: Option<&str>| Refused::text_as_said(Sent::Query, "seats", sentence, text, "Int", None);
        assert_eq!(read("missing query param `seats`", None), Refused::missing_text(Sent::Query, "seats", "Int"));
        let typed = Refused::text(Sent::Query, "seats", "`two` is not a whole number", Some("two"), "Int");
        assert_eq!(read("query param `seats`: `two` is not a whole number", Some("two")), typed.clone().of_value(json!("two")));
        assert_eq!(typed.sentence(), "query param `seats`: `two` is not a whole number");
        let twice = read("query param `seats` is given 2 times, but holds one value", Some("1"));
        assert_eq!(twice.message(), twice.sentence());
        assert_eq!(RefusedInput::new("invalid_query", Vec::new()), None);
    }
}
