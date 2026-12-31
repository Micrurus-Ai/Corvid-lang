//! A refused input: the values of a request that were refused, and the
//! body that answers them (docs/proposals/one-shape-for-a-refused-input.md).
//!
//! [`RefusedInput::to_json`] is the one place that body is written (as
//! text, with each value as it was sent, [`RefusedInput::to_json_text`]), and
//! [`Refused::entry`] the one place an entry of its `refused` list is.
//! `corvid serve` and a built server both answer through them, so a refused
//! value reads the same whichever server ran the program.
//!
//! What a person is told is one sentence, the same however the value
//! arrived and whichever kind of rule refused it: an entry's `message`
//! ([`Refused::message`], worded in [`crate::refusal_words`]), and
//! `detail`, made from the list ([`RefusedInput::detail`]).
//!
//! Beside the list, `path`, `rule` and `message` are always the first
//! entry's own ([`BESIDE_THE_LIST`], docs/proposals/a-refusal-has-one-shape.md).
//!
//! Today the answer still differs by how a value arrived and by which
//! kind of rule refused it in the `error` code, the older keys beside the
//! list ([`OLDER_KEYS`]) and the encoding of `found`. This type carries
//! those differences; the later slices of the proposal remove them. Every entry says which part
//! of the request its value was sent in, as `in` ([`Sent::part`]).

use serde_json::{json, Value};

pub use crate::refusal_words::{Kind, Why};
use crate::request_names::path_in_request_text;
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

/// What refused a value, with what each kind of refusal carries in the
/// keys that are older than `message`. What a person is told is one
/// sentence whichever of these it is: [`Refused::message`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusedBy {
    /// The JSON decoder: the value is not of its type, or a built-in rule
    /// refuses it. `expected` and `found` are the decoder's own words
    /// (`a number between 1 and 6`; `0`, `a string`, `no value ...`),
    /// `rule` what refused it as the source writes it, when that is not
    /// simply the expected type, and `why` what it was refused for.
    Decoder { expected: String, found: String, rule: Option<String>, why: Why },
    /// A rule of the program's own: the calc `name` on the field `slot`
    /// (`Order.sku`, by its declaring type), the author's `words` from
    /// `else "..."`, and the value as public JSON text, a `Secret` redacted.
    OwnRule { slot: String, name: String, words: Option<String>, found: String },
    /// Request text with nothing sent under a required name. `rule` is the
    /// field's type.
    MissingText { rule: String },
    /// Request text that is not a value of its type or of its rule, or a
    /// name given more often than it holds values. `why` is what it was
    /// refused for; `text` is what was sent, or what a rule measured for a
    /// list (`a list of 3 items`); `rule` is the rule as the source writes
    /// it, or the type.
    Text { why: Why, text: Option<String>, rule: String },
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
    /// `value` as the JSON text that was sent, when `value` would write a
    /// number other than the one sent (`1e-500` where `value` holds `0.0`,
    /// [`crate::sent_json`]). An entry then writes this text as its
    /// `value` ([`RefusedInput::to_json_text`]), never the other number.
    pub value_as_sent: Option<String>,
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
    /// A value the JSON decoder refused at `path`. It carries no value,
    /// and does not say why: [`Refused::of_value`] says what was sent, and
    /// [`Refused::because`] what it was refused for.
    pub fn by_decoder(sent: Sent, path: impl Into<String>, expected: impl Into<String>, found: impl Into<String>, rule: Option<&str>) -> Self {
        let by = RefusedBy::Decoder { expected: expected.into(), found: found.into(), rule: rule.map(str::to_string), why: Why::NotAccepted };
        Self { path: path.into(), under: None, sent, by, value: None, value_as_sent: None, label: None }
    }

    /// This refusal, made because of `why`: what [`Refused::message`]
    /// says. A rule of the program's own says its author's words, and
    /// nothing sent is always [`Why::Missing`]; neither is changed.
    pub fn because(mut self, because: Why) -> Self {
        if let RefusedBy::Decoder { why, .. } | RefusedBy::Text { why, .. } = &mut self.by {
            *why = because;
        }
        self
    }

    /// The first refusal `error` carries, with the value the decoder says
    /// was sent there and the label it gave the field.
    pub fn from_decoder(sent: Sent, error: &JsonDecodeError) -> Self {
        Self { path: error.path.clone(), under: None, sent, by: error.refused_by(), value: error.value.clone(), value_as_sent: error.value_as_sent.clone(), label: error.label.clone() }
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
        self.value_as_sent = None;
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
        Self { path: path.into(), under: None, sent, by, value, value_as_sent: None, label: None }
    }

    /// Request text with nothing sent under the required `name`, whose
    /// type is `rule`.
    pub fn missing_text(sent: Sent, name: impl AsRef<str>, rule: impl Into<String>) -> Self {
        Self { path: path_in_request_text(name.as_ref()), under: None, sent, by: RefusedBy::MissingText { rule: rule.into() }, value: None, value_as_sent: None, label: None }
    }

    /// Request text under `name` that is not a value of its type or rule:
    /// `why` it was refused, the `text` that was sent or measured, and
    /// `rule`. It carries no value, since `text` may be a measure;
    /// [`Refused::of_value`] says what was sent.
    pub fn text(sent: Sent, name: impl AsRef<str>, why: Why, text: Option<&str>, rule: impl Into<String>) -> Self {
        let by = RefusedBy::Text { why, text: text.map(str::to_string), rule: rule.into() };
        Self { path: path_in_request_text(name.as_ref()), under: None, sent, by, value: None, value_as_sent: None, label: None }
    }

    /// A value the program asked a field's rule about and returned refused
    /// (`Type.field.check(value)`, [`crate::returned_refusal`]): the
    /// `field`, the `rule` as the source writes it, the `message` the
    /// check gave, which is the sentence a refused input of that rule is
    /// told, and what was `found`, as the check showed it. The value
    /// carried is `found` read as JSON, when it is JSON written just so
    /// and not a `Secret`'s marker: text is text and a number a number,
    /// while a list, shown by its length, carries none.
    pub fn returned(sent: Sent, field: impl Into<String>, rule: impl Into<String>, message: impl Into<String>, found: impl Into<String>) -> Self {
        let found = found.into();
        let value = serde_json::from_str::<Value>(&found)
            .ok()
            .filter(|value| value.to_string() == found && value.as_str() != Some(crate::REDACTED_SECRET));
        let by = RefusedBy::Text { why: Why::OwnRule { words: Some(message.into()) }, text: Some(found), rule: rule.into() };
        Self { path: field.into(), under: None, sent, by, value, value_as_sent: None, label: None }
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
    pub fn text_by_rule(sent: Sent, name: impl AsRef<str>, raw: Option<&str>, error: &JsonDecodeError, label: Option<&str>) -> Self {
        let rule = error.rule.as_deref().unwrap_or(&error.expected);
        let mut refused = Self::text(sent, name, error.why.clone(), Some(raw.unwrap_or(&error.found)), rule);
        refused.value = match raw {
            Some(typed) => Some(Value::String(typed.to_string())),
            None => error.value.clone(),
        };
        refused.label = label.map(str::to_string).or_else(|| error.label.clone());
        refused
    }

    /// Request text under `name` refused for `why`, as the reader of
    /// request text says it ([`crate::request_text`]): nothing sent
    /// ([`Why::Missing`], which is [`Refused::missing_text`]), text that
    /// is not a value of the field's type, or a name given more than once.
    /// `rule` is the field's type, by the name the decoder gives it
    /// ([`crate::text_type_name`]).
    ///
    /// What refused text that is not a value of its type is what a JSON
    /// value there is told refused it: the type, or for a choice its
    /// options (`one of Small, Large`, [`Why::expected_of_text`]), so an
    /// entry's `rule` is the same however the value was sent.
    ///
    /// The value carried is `text`, the text that was typed, when one was.
    /// `label` is the field's `shown as`, from a caller that holds the
    /// field; `None` leaves the label to be made from `name`.
    pub fn text_refused(sent: Sent, name: &str, why: Why, text: Option<&str>, rule: &str, label: Option<&str>) -> Self {
        let refused = match why {
            Why::Missing => Self::missing_text(sent, name, rule),
            why => {
                let rule = match &why {
                    Why::NotA(_) => why.expected_of_text(rule).unwrap_or_else(|| rule.to_string()),
                    _ => rule.to_string(),
                };
                let mut refused = Self::text(sent, name, why, text, rule);
                refused.value = text.map(|typed| Value::String(typed.to_string()));
                refused
            }
        };
        refused.shown_as(label)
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

    /// Why the value was refused, whichever way it arrived and whichever
    /// kind of rule refused it.
    pub fn why(&self) -> Why {
        match &self.by {
            RefusedBy::Decoder { why, .. } | RefusedBy::Text { why, .. } => why.clone(),
            RefusedBy::OwnRule { words, .. } => Why::OwnRule { words: words.clone() },
            RefusedBy::MissingText { .. } => Why::Missing,
        }
    }

    /// One sentence for a person, saying what to write there: complete,
    /// without the field's name and without the value, so a page puts it
    /// under the field as it is. The same sentence for a JSON body, a
    /// form, a query, a path and a flag ([`Why::message`], the one place a
    /// refusal is put into words).
    pub fn message(&self) -> String {
        self.why().message()
    }

    /// This refusal as one line that names the place as a program does:
    /// `` `date`: Write the date as 2027-03-13. `` What `detail` says of
    /// the first refused value.
    pub fn line(&self) -> String {
        one_line(&self.place(), &self.message())
    }

    /// What was found there, in the encoding this kind of refusal has
    /// today.
    pub fn found(&self) -> &str {
        match &self.by {
            RefusedBy::Decoder { why: Why::Missing, .. } | RefusedBy::MissingText { .. } => "nothing",
            RefusedBy::Decoder { found, .. } | RefusedBy::OwnRule { found, .. } => found,
            RefusedBy::Text { text, .. } => text.as_deref().unwrap_or("nothing"),
        }
    }

    /// What was expected there and what was found, in words, as the keys
    /// `expected` and `found` beside an answer's list say them of its
    /// first entry: the one place the pair is made, for every way a value
    /// arrives. `None` for a rule of the program's own, which has no such
    /// words.
    ///
    /// The JSON decoder's refusal says its own. Request text says what the
    /// decoder says was expected of a JSON value the same rule or type
    /// refuses ([`Why::expected_of_text`]), and for what was found the
    /// text as it was sent, or for a list what the rule measured (`a list
    /// of 3 items`), which is what its entry's `found` says. A field left
    /// out is found as a JSON body's is: [`crate::FIELD_MISSING`].
    pub fn expected_and_found(&self) -> Option<(String, String)> {
        match &self.by {
            RefusedBy::Decoder { expected, found, .. } => Some((expected.clone(), found.clone())),
            RefusedBy::OwnRule { .. } => None,
            RefusedBy::MissingText { rule } => Some((rule.clone(), crate::FIELD_MISSING.to_string())),
            RefusedBy::Text { why, text, rule } => {
                let found = text.clone().unwrap_or_else(|| crate::FIELD_MISSING.to_string());
                Some((why.expected_of_text(rule)?, found))
            }
        }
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
            RefusedBy::Decoder { why, .. } => *why == Why::Missing,
            RefusedBy::OwnRule { .. } => false,
            RefusedBy::MissingText { .. } => true,
            RefusedBy::Text { text, .. } => text.is_none(),
        }
    }

    /// What an entry shows of the value that was sent: the value carried,
    /// unless nothing was sent there or it is longer than
    /// [`LONGEST_VALUE_SHOWN`] characters of JSON.
    ///
    /// A value whose JSON as sent differs from how `value` writes it is not
    /// this: `value` would name another number. It is
    /// [`Refused::value_as_sent_shown`].
    pub fn value_shown(&self) -> Option<&Value> {
        if self.value_as_sent.is_some() {
            return None;
        }
        let value = self.value.as_ref().filter(|_| !self.missing())?;
        (value.to_string().chars().count() <= LONGEST_VALUE_SHOWN).then_some(value)
    }

    /// The JSON text of the value that was sent, as it was sent, when an
    /// entry shows it and `value` would write it differently: what
    /// [`RefusedInput::to_json_text`] writes as the entry's `value`.
    ///
    /// Text a JSON reader cannot read back is not shown either: a number
    /// out of a 64-bit float's range (`1e400`), alone or in a list or a
    /// record. serde_json refuses a whole answer for it, so the program
    /// correcting the value could not read the refusal at all; `found`
    /// names the number as it was sent. The stand-in the number was read
    /// as is never shown in its place ([`Refused::value_shown`]).
    pub fn value_as_sent_shown(&self) -> Option<&str> {
        let text = self.value_as_sent.as_deref().filter(|_| self.value.is_some() && !self.missing())?;
        (text.chars().count() <= LONGEST_VALUE_SHOWN && serde_json::from_str::<Value>(text).is_ok()).then_some(text)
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

/// One line about the value at `place`, as a log, a terminal and `detail`
/// name it: the place as a program writes it, then the sentence
/// (`` `date`: Write the date as 2027-03-13. ``). The sentence alone when
/// the whole of that part of the request was refused, which has no place.
/// `corvid act` names a flag so too: `` `--date`: ... ``.
pub fn one_line(place: &str, message: &str) -> String {
    if place.is_empty() {
        message.to_string()
    } else {
        format!("`{place}`: {message}")
    }
}

/// The one line about request text at `place` that was refused for `why`,
/// for an answer that names one value and carries no list of them.
pub fn one_line_because(place: &str, why: &Why) -> String {
    one_line(place, &why.message())
}

fn rule_of(by: &RefusedBy) -> &str {
    match by {
        RefusedBy::Decoder { expected, rule, .. } => rule.as_deref().unwrap_or(expected),
        RefusedBy::OwnRule { name, .. } => name,
        RefusedBy::MissingText { rule } | RefusedBy::Text { rule, .. } => rule,
    }
}

/// The keys of the first entry that are written beside the `refused` list
/// as well, with the entry's own values: which value was refused, what
/// refused it, and the sentence for a person. A caller that reads only
/// the top of an answer finds the field there whatever refused it: a
/// built-in rule, a rule of the program's own, a form's or a query's text,
/// one of an action's several parameters.
pub const BESIDE_THE_LIST: [&str; 3] = ["path", "rule", "message"];

/// The keys beside the list that are older than the list and are not
/// always there. `expected` and `found` are written whenever the first
/// value's type or a built-in rule refused it, however it was sent
/// ([`Refused::expected_and_found`]); `parameter` and `field` each only
/// for the kind of refusal that always had it. `found` beside the list
/// differs from the entry's for a field left out (`no value (the field is
/// missing)` beside the entry's `nothing`); read `missing`.
pub const OLDER_KEYS: [&str; 4] = ["expected", "found", "parameter", "field"];

/// What the keys beside an answer's `refused` list say.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Beside {
    /// The first entry: `detail` is made from the list, and the other
    /// keys are the ones its kind of refusal has.
    First,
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

    /// Today's `error` code.
    pub fn error(&self) -> &str {
        &self.error
    }

    /// Every refused value, in the order what was sent is read.
    pub fn refused(&self) -> &[Refused] {
        &self.refused
    }

    /// The one line, `detail`, made from the list: the first refused
    /// value's place and sentence ([`Refused::line`]), and how many more
    /// were refused. The same whichever rule refused the first and however
    /// it was sent. A refusal of the request as a whole says its own
    /// sentence.
    pub fn detail(&self) -> String {
        let (Beside::First, Some(first)) = (&self.beside, self.refused.first()) else {
            return match &self.beside {
                Beside::Whole(detail) => detail.clone(),
                Beside::First => String::new(),
            };
        };
        match self.refused.len() - 1 {
            0 => first.line(),
            1 => format!("{} (1 more value was refused.)", first.line()),
            more => format!("{} ({more} more values were refused.)", first.line()),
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
    /// are always written. When the keys beside the list describe its
    /// first entry, the keys of [`BESIDE_THE_LIST`] are written there
    /// too, each copied from that entry: they say what `refused[0]` says,
    /// whatever refused the value and however it was sent
    /// (docs/proposals/a-refusal-has-one-shape.md).
    ///
    /// Of the older keys ([`OLDER_KEYS`]), `expected` and `found` are
    /// written whenever the first value's type or a built-in rule refused
    /// it, however it was sent: the pair [`Refused::expected_and_found`]
    /// gives, which is the one place it is made. `parameter` is written
    /// for the decoder's refusal in one of an action's several, and
    /// `field` for a rule of the program's own.
    pub fn to_json(&self) -> Value {
        let mut body = json!({ "error": self.error, "detail": self.detail() });
        let entries: Vec<Value> = self.refused.iter().map(Refused::entry).collect();
        let first = match &self.beside {
            Beside::First => self.refused.first().zip(entries.first().cloned()),
            Beside::Whole(_) => None,
        };
        if !entries.is_empty() {
            body["refused"] = Value::Array(entries);
        }
        let Some((first, entry)) = first else { return body };
        for key in BESIDE_THE_LIST {
            body[key] = entry[key].clone();
        }
        if let Some((expected, found)) = first.expected_and_found() {
            body["expected"] = json!(expected);
            body["found"] = json!(found);
        }
        match &first.by {
            RefusedBy::Decoder { .. } => {
                if let Some(parameter) = &first.under {
                    body["parameter"] = json!(parameter);
                }
            }
            RefusedBy::OwnRule { slot, .. } => {
                body["field"] = json!(slot);
            }
            RefusedBy::MissingText { .. } | RefusedBy::Text { .. } => {}
        }
        body
    }

    /// [`RefusedInput::to_json`] as the text a server answers with: each
    /// entry's `value` is what was sent, as it was sent, even a number a
    /// `serde_json::Value` cannot hold (`1e-500`, `1.00000000000000001`).
    /// Both servers write a refused input's answer through here.
    pub fn to_json_text(&self) -> String {
        let body = self.to_json();
        let as_sent: Vec<Option<&str>> = self.refused.iter().map(Refused::value_as_sent_shown).collect();
        if as_sent.iter().all(Option::is_none) {
            return body.to_string();
        }
        serde_json::to_string(&WithValuesAsSent { body: &body, as_sent: &as_sent }).expect("JSON writes")
    }
}

/// An answer's body, each entry of its `refused` list with the `value`
/// that was sent written as it was sent. The entry has no `value` of its
/// own then ([`Refused::value_shown`]), and `value` is its last key in
/// either order a JSON object keeps, so it is written last.
struct WithValuesAsSent<'a> {
    body: &'a Value,
    as_sent: &'a [Option<&'a str>],
}

impl serde::Serialize for WithValuesAsSent<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::{SerializeMap, SerializeSeq};
        struct Entry<'a>(&'a Value, Option<&'a str>);
        impl serde::Serialize for Entry<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let (Value::Object(fields), Some(text)) = (self.0, self.1) else { return self.0.serialize(serializer) };
                let mut map = serializer.serialize_map(Some(fields.len() + 1))?;
                for (key, value) in fields {
                    map.serialize_entry(key, value)?;
                }
                map.serialize_entry(VALUE_KEY, &crate::sent_json::raw_json(text))?;
                map.end()
            }
        }
        struct Entries<'a>(&'a [Value], &'a [Option<&'a str>]);
        impl serde::Serialize for Entries<'_> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
                for (index, entry) in self.0.iter().enumerate() {
                    seq.serialize_element(&Entry(entry, self.1.get(index).copied().flatten()))?;
                }
                seq.end()
            }
        }
        let Value::Object(fields) = self.body else { return self.body.serialize(serializer) };
        let mut map = serializer.serialize_map(Some(fields.len()))?;
        for (key, value) in fields {
            match (key.as_str(), value) {
                ("refused", Value::Array(entries)) => map.serialize_entry(key, &Entries(entries, self.as_sent))?,
                _ => map.serialize_entry(key, value)?,
            }
        }
        map.end()
    }
}

impl std::fmt::Display for RefusedInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.detail())
    }
}


#[cfg(test)]
mod every_sentence;
#[cfg(test)]
mod tests;
