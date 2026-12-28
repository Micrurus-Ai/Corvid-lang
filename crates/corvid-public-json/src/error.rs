//! Decode failures and the decode policy for undeclared object keys.

use serde_json::{json, Value as J};

use crate::refusal_words::{Kind, Why};

/// How a record decode treats object keys that are not declared fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownFields {
    /// Skip undeclared keys. The default for `T.from_json`, because
    /// external APIs add fields without notice.
    Ignore,
    /// Fail on the first undeclared key. Route bodies use this, as
    /// the published contract declares `additionalProperties: false`.
    Reject,
}

/// A decode failure located at a JSON path such as `items[2].price`.
/// The root is the empty path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonDecodeError {
    pub path: String,
    pub expected: String,
    pub found: String,
    /// What refused the value, as the source writes it, when that is not
    /// simply the expected type: `between(1, 120)`, `not_blank`.
    pub rule: Option<String>,
    /// The other fields refused in the same value, when the decode was
    /// asked for every refusal ([`crate::decode_every_refusal`]); empty
    /// otherwise. This one is the first.
    pub also: Vec<JsonDecodeError>,
    /// The decode stopped at [`MOST_REFUSED`], so more may be refused.
    pub stopped_at_most: bool,
    /// The JSON that was sent at `path` and refused, when it may be shown
    /// back: `None` when nothing was sent there, and when the type at that
    /// place is or can hold a `Secret` ([`corvid_ir::holds_secret`]). The
    /// decoder sets it where it refuses a value; a refusal's entry writes
    /// it as `value`.
    pub value: Option<J>,
    /// `value` as the JSON text that was sent, when `value` would write a
    /// number other than the one sent: `1e-500` where `value` holds `0.0`
    /// ([`crate::sent_json`]). `None` when `value` writes what was sent.
    pub value_as_sent: Option<String>,
    /// What a page calls the field this refusal is about: its `shown as`,
    /// or the label made from its name ([`corvid_ir::IrField::shown_label`]).
    /// The decoder sets it where it refuses a record's field, which is
    /// where it holds the field; for a value nested in a list, it is the
    /// label of the field the list is. `None` where no field is in hand,
    /// and a refusal's entry then makes the label from the path.
    pub label: Option<String>,
    /// Why the value was refused, which is what a person is told
    /// ([`crate::refusal_words::Why::message`]). The decoder says it where
    /// it refuses a value; `expected` and `found` stay its words for the
    /// program's author and for the keys that carry them.
    pub why: Why,
}

/// The most refusals one decode reports. Past it the decode stops reading
/// the value, so a hostile body cannot make a server build and discard a
/// great many values (docs/proposals/one-answer-for-every-refused-value.md).
pub const MOST_REFUSED: usize = 50;

impl JsonDecodeError {
    pub fn new(path: &str, expected: impl Into<String>, found: impl Into<String>) -> Self {
        Self { path: path.to_string(), expected: expected.into(), found: found.into(), rule: None, also: Vec::new(), stopped_at_most: false, value: None, value_as_sent: None, label: None, why: Why::NotAccepted }
    }

    /// The refusal of a place where nothing was sent and a value is
    /// needed: a record's field, an action's parameter.
    pub fn missing(path: &str, expected: impl Into<String>, found: impl Into<String>) -> Self {
        Self::new(path, expected, found).because(Why::Missing)
    }

    /// This refusal, made because of `why`.
    pub fn because(mut self, why: Why) -> Self {
        self.why = why;
        self
    }

    /// This refusal, of a value that is not a `kind`, unless it already
    /// says why: the place that refused it knew more.
    pub(crate) fn not_a(mut self, kind: Option<Kind>) -> Self {
        if let (Why::NotAccepted, Some(kind)) = (&self.why, kind) {
            self.why = Why::NotA(kind);
        }
        self
    }

    /// This refusal, when it is of the very value at `place`, which is
    /// held to `rule`: an amount it shows as an example is one the rule
    /// accepts ([`Why::in_a_place_held_to`]). A refusal of a value deeper
    /// in is of another place, with a rule of its own or none.
    pub(crate) fn held_to(mut self, place: &str, rule: Option<&corvid_ast::Refinement>) -> Self {
        if self.path == place {
            self.why = self.why.in_a_place_held_to(rule);
        }
        self
    }

    /// This refusal and every refusal it carries, each named `label`, what
    /// a page calls the field they are in, unless one already has a name:
    /// a record deeper in names its own fields first.
    pub fn in_field(mut self, label: &str) -> Self {
        for refusal in std::iter::once(&mut self.label).chain(self.also.iter_mut().map(|also| &mut also.label)) {
            refusal.get_or_insert_with(|| label.to_string());
        }
        self
    }

    /// This refusal, of `value`, the JSON that was sent there. Only for a
    /// value that may be shown back: never one that is or can hold a
    /// `Secret`.
    /// When `value` holds a number a `Value` writes differently from how
    /// it was sent, the JSON as sent is kept too ([`crate::sent_json`]).
    pub fn of_value(mut self, value: &J) -> Self {
        self.value = Some(value.clone());
        self.value_as_sent = crate::sent_json::json_as_sent(value);
        self
    }

    /// This refusal, made by `rule` as the source writes it.
    pub fn by_rule(mut self, rule: impl Into<String>) -> Self {
        self.rule = Some(rule.into());
        self
    }

    /// Every refusal this error carries, the first first.
    pub fn refusals(&self) -> impl Iterator<Item = &JsonDecodeError> {
        std::iter::once(self).chain(self.also.iter())
    }

    /// This refusal, the first this error carries, as what refused a value.
    pub(crate) fn refused_by(&self) -> crate::refused_input::RefusedBy {
        crate::refused_input::RefusedBy::Decoder { expected: self.expected.clone(), found: self.found.clone(), rule: self.rule.clone(), why: self.why.clone() }
    }

    /// A one-line message for people: ``at `tag`: expected String, found number``.
    /// A value a built-in rule refused is told in the sentence a run, a
    /// built program and the compiler stop with ([`corvid_ast::rule_refusal`]),
    /// the place being where the value sits in the JSON:
    /// ``` `quantity`: Write a number between 1 and 99 (this value is 100, which `between(1, 99)` refuses) ```,
    /// or in the author's words when the rule has them. It is what `with
    /// repair N` tells a model about its reply, on both engines, and what
    /// a refused `from_json` and a tool's refused answer say.
    pub fn message(&self) -> String {
        if let (Some(told), Some(spelled)) = (self.why.rule_told(), &self.rule) {
            // `rule_refusal`'s own writer, given what it would give it:
            // the rule as the source spells it and what a person is told.
            let (before, after) = corvid_ast::calc_rule_refusal(&self.path, spelled, Some(&told));
            return format!("{before}{}{after}", self.found);
        }
        if self.path.is_empty() {
            format!("expected {}, found {}", self.expected, self.found)
        } else {
            format!("at `{}`: expected {}, found {}", self.path, self.expected, self.found)
        }
    }

    /// The structured form returned to HTTP clients.
    pub fn to_json(&self) -> J {
        json!({ "path": self.path, "expected": self.expected, "found": self.found })
    }
}

impl std::fmt::Display for JsonDecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for JsonDecodeError {}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ast::{Measured, Refinement};

    fn refused(path: &str, rule: &Refinement, found: &str) -> JsonDecodeError {
        JsonDecodeError::new(path, "", found).by_rule(rule.describe()).because(Why::rule(rule, Measured::Number))
    }

    /// A value a built-in rule refuses is told in the sentence a run stops
    /// with (`corvid_ast::rule_refusal`), placed by its path; a value that
    /// is the whole of what was read names no place.
    #[test]
    fn a_broken_rule_is_told_the_sentence_a_run_stops_with() {
        let plain = Refinement::Between { min: 0, max: 150, message: None };
        let worded = Refinement::Between { min: 1, max: 99, message: Some("Order between 1 and 99".into()) };
        let (before, after) = corvid_ast::rule_refusal("people[0].age", &plain, Measured::Number);
        assert_eq!(refused("people[0].age", &plain, "969").message(), format!("{before}969{after}"));
        assert_eq!(refused("age", &plain, "969").message(), "`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)");
        assert_eq!(refused("quantity", &worded, "100").message(), "`quantity`: Order between 1 and 99 (this value is 100, which `between(1, 99)` refuses)");
        assert_eq!(refused("", &plain, "969").message(), "Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)");
        // Any other refusal keeps its words for the program's author.
        assert_eq!(JsonDecodeError::new("tag", "String", "a number").message(), "at `tag`: expected String, found a number");
    }
}

/// The record declaration of the compiler-known `JsonError`: the
/// reserved [`corvid_types::JSON_ERROR_TYPE_ID`] and the String fields
/// [`corvid_types::json_error_fields`] lists, in that order.
pub fn json_error_decl() -> corvid_ir::IrType {
    let span = corvid_ast::Span::new(0, 0);
    corvid_ir::IrType {
        id: corvid_types::JSON_ERROR_TYPE_ID,
        name: "JsonError".into(),
        fields: corvid_types::json_error_fields()
            .into_iter()
            .map(|(name, ty)| corvid_ir::IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

/// The record declaration of the compiler-known `Segment` (Native model
/// inference N4d): the reserved [`corvid_types::SEGMENT_TYPE_ID`] and the
/// fields [`corvid_types::segment_fields`] lists, in that order, so a
/// transcript crosses JSON as `{"end", "start", "text"}`, its times as
/// their exact duration text.
pub fn segment_decl() -> corvid_ir::IrType {
    let span = corvid_ast::Span::new(0, 0);
    corvid_ir::IrType {
        id: corvid_types::SEGMENT_TYPE_ID,
        name: "Segment".into(),
        fields: corvid_types::segment_fields()
            .into_iter()
            .map(|(name, ty)| corvid_ir::IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

/// The record declaration of the compiler-known `Refused`
/// (`docs/proposals/ask-a-rule-before-storing.md`): the reserved
/// [`corvid_types::REFUSED_TYPE_ID`] and the String fields
/// [`corvid_types::refused_fields`] lists, so a refusal crosses JSON as
/// `{"field", "found", "message", "rule"}`.
pub fn refused_decl() -> corvid_ir::IrType {
    let span = corvid_ast::Span::new(0, 0);
    corvid_ir::IrType {
        id: corvid_types::REFUSED_TYPE_ID,
        name: "Refused".into(),
        fields: corvid_types::refused_fields()
            .into_iter()
            .map(|(name, ty)| corvid_ir::IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

/// The record declaration of the compiler-known `TextChunk` (embeddings
/// E4b): the reserved [`corvid_types::TEXT_CHUNK_TYPE_ID`] and the fields
/// [`corvid_types::text_chunk_fields`] lists, so a chunk crosses JSON as
/// `{"end", "start", "text"}`.
pub fn text_chunk_decl() -> corvid_ir::IrType {
    let span = corvid_ast::Span::new(0, 0);
    corvid_ir::IrType {
        id: corvid_types::TEXT_CHUNK_TYPE_ID,
        name: "TextChunk".into(),
        fields: corvid_types::text_chunk_fields()
            .into_iter()
            .map(|(name, ty)| corvid_ir::IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

/// The record declaration of a `Ranked<item>` (embeddings E2): the
/// reserved [`corvid_types::RANKED_TYPE_ID`] and the fields
/// [`corvid_types::Type::ranked_fields`] lists, so a search result crosses
/// JSON as `{"item", "score"}`.
pub fn ranked_decl(item: &corvid_types::Type) -> corvid_ir::IrType {
    let span = corvid_ast::Span::new(0, 0);
    corvid_ir::IrType {
        id: corvid_types::RANKED_TYPE_ID,
        name: "Ranked".into(),
        fields: corvid_types::Type::ranked_fields(item)
            .into_iter()
            .map(|(name, ty)| corvid_ir::IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

/// The record declaration of a `model.Outputs` (Native model inference
/// N6): the reserved [`corvid_types::MODEL_OUTPUTS_TYPE_ID`], the name a
/// program writes, and a field per output in the file's order, so a
/// model's outputs cross JSON as an object of tensors.
pub fn model_outputs_decl(outputs: &corvid_types::ModelOutputs) -> corvid_ir::IrType {
    let span = corvid_ast::Span::new(0, 0);
    corvid_ir::IrType {
        id: corvid_types::MODEL_OUTPUTS_TYPE_ID,
        name: outputs.type_name(),
        fields: outputs
            .fields
            .iter()
            .map(|(name, ty)| corvid_ir::IrField { name: name.clone(), ty: ty.clone(), refinement: None, label: None, json_key: None, span })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

/// The sum-type declaration of a `Conflict<Row>` (B09): the reserved
/// [`corvid_types::CONFLICT_TYPE_ID`] and one variant per
/// [`corvid_types::ConflictCase`], in order, whose one field, if it has
/// one, is the row. Encoding and decoding read a conflict through it, so
/// it crosses JSON exactly as a declared sum type does.
pub fn conflict_decl(row: &corvid_types::Type) -> corvid_ir::IrType {
    let span = corvid_ast::Span::new(0, 0);
    corvid_ir::IrType {
        id: corvid_types::CONFLICT_TYPE_ID,
        name: "Conflict".into(),
        fields: Vec::new(),
        variants: corvid_types::ConflictCase::ALL
            .into_iter()
            .map(|case| corvid_ir::IrEnumVariant {
                name: case.name().into(),
                fields: case
                    .field()
                    .map(|name| corvid_ir::IrField { name: name.into(), ty: row.clone(), refinement: None, label: None, json_key: None, span })
                    .into_iter()
                    .collect(),
                status: None,
                span,
            })
            .collect(),
        span,
    }
}

/// The record declaration of the compiler-known `Failure` a `try ...
/// else failure -> ...` fallback reads: the reserved
/// [`corvid_types::FAILURE_TYPE_ID`] and the fields
/// [`corvid_types::failure_fields`] lists, in that order, so a failure
/// crosses JSON as `{"call", "kind", "message"}`. Native code declares the
/// same record, its `kind` the native sum type.
pub fn failure_decl() -> corvid_ir::IrType {
    let span = corvid_ast::Span::new(0, 0);
    corvid_ir::IrType {
        id: corvid_types::FAILURE_TYPE_ID,
        name: "Failure".into(),
        fields: corvid_types::failure_fields()
            .into_iter()
            .map(|(name, ty)| corvid_ir::IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span })
            .collect(),
        variants: Vec::new(),
        span,
    }
}

/// The sum-type declaration of the compiler-known `FailureKind`: one unit
/// variant per [`corvid_ast::FailureKind`], each kind's index its variant
/// index, so a kind crosses JSON as an ordinary variant.
pub fn failure_kind_decl() -> corvid_ir::IrType {
    let span = corvid_ast::Span::new(0, 0);
    corvid_ir::IrType {
        id: corvid_types::FAILURE_KIND_TYPE_ID,
        name: "FailureKind".into(),
        fields: Vec::new(),
        variants: corvid_ast::FailureKind::ALL
            .into_iter()
            .map(|kind| corvid_ir::IrEnumVariant { name: kind.name().into(), fields: Vec::new(), status: None, span })
            .collect(),
        span,
    }
}

/// Why a connector's response does not fit the type its operation
/// declares, on every tier: ``the response does not match `Charge` at
/// `amount`: expected an integer, found "five hundred"``. The interpreter
/// and native code word a connector's unusable answer, and an `on failure`
/// variant's reason, from this.
pub fn response_mismatch(
    ty: &corvid_types::Type,
    types_by_id: &std::collections::HashMap<corvid_resolve::DefId, &corvid_ir::IrType>,
    error: &JsonDecodeError,
) -> String {
    format!("the response does not match `{}` {}", declared_name(ty, types_by_id), error.message())
}

/// A type as the source writes it, with records and enums by name.
pub fn declared_name(
    ty: &corvid_types::Type,
    types_by_id: &std::collections::HashMap<corvid_resolve::DefId, &corvid_ir::IrType>,
) -> String {
    use corvid_types::Type;
    match ty {
        Type::Struct(id) => types_by_id.get(id).map(|decl| decl.name.clone()).unwrap_or_else(|| ty.display_name()),
        Type::List(inner) => format!("List<{}>", declared_name(inner, types_by_id)),
        Type::Option(inner) => format!("Option<{}>", declared_name(inner, types_by_id)),
        Type::Result(ok, err) => format!("Result<{}, {}>", declared_name(ok, types_by_id), declared_name(err, types_by_id)),
        other => other.display_name(),
    }
}

/// What a tool or connector call says when its answer does not fit the
/// type it declares, on every tier: ``tool `lookup`: at `count`: expected an
/// integer, found "x"``. `kind` is `tool` or `connector`, and `problem` is
/// the decoder's message. An `Unusable` failure's message is this after
/// `unusable reply: `, so a fallback reads the same text whichever tier ran.
pub fn unusable_answer(kind: &str, call: &str, problem: &str) -> String {
    format!("{kind} `{call}`: {problem}")
}

/// Parse JSON text. Text that is not JSON fails at the root path,
/// naming where the text stopped making sense.
pub fn parse_json_text(text: &str) -> Result<J, JsonDecodeError> {
    serde_json::from_str(text).map_err(|error| not_json(crate::sent_json::NotJson::of(&error, text.as_bytes())))
}

/// [`parse_json_text`], keeping the text of each number as it was sent
/// ([`crate::sent_json`]): what `T.from_json(text)` reads.
pub fn read_json_text(text: &str) -> Result<crate::sent_json::SentJson, JsonDecodeError> {
    crate::sent_json::SentJson::read(text.as_bytes()).map_err(not_json)
}

/// What a program is told was found where JSON text was wanted. Where the
/// text stops being JSON is read from the one place that knows
/// ([`crate::sent_json::NotJson`]), which words it for a request's body.
fn not_json(why: crate::sent_json::NotJson) -> JsonDecodeError {
    let position = format!("line {}, column {}", why.line(), why.column());
    let found = if why.ends_early() { format!("text that ends early, at {position}") } else { format!("text that is not valid JSON at {position}") };
    JsonDecodeError::new("", "JSON text", found)
}
