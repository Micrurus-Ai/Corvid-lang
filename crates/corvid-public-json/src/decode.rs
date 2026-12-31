//! The decoder: JSON plus a Corvid type in, a built value or a located
//! [`JsonDecodeError`] out.

use crate::error::{JsonDecodeError, UnknownFields};
use crate::refusal_words::{holds_nul, Kind, Why};
use corvid_ast::Measured;
use corvid_ir::{IrField, IrType};
use corvid_resolve::DefId;
use corvid_types::Type;
use serde_json::Value as J;
use std::collections::HashMap;

/// Builds values of one representation as the decoder accepts JSON.
///
/// Every method receives values the decoder has already checked
/// against the type, so building cannot fail. When a later part of the
/// same JSON fails, the decoder hands each value it has built back
/// through [`ValueBuilder::discard`], so a representation that counts
/// references can release them.
pub trait ValueBuilder {
    type Value;

    fn int(&mut self, value: i64) -> Self::Value;
    fn float(&mut self, value: f64) -> Self::Value;
    fn string(&mut self, value: &str) -> Self::Value;
    fn bool(&mut self, value: bool) -> Self::Value;
    /// `value` at `confidence`, read from an `Uncertain<T>`'s form
    /// (CV-6). A builder whose values carry no confidence keeps the value.
    fn uncertain(&mut self, value: Self::Value, _confidence: f64) -> Self::Value {
        value
    }
    fn nothing(&mut self) -> Self::Value;
    /// `None` of the `Option` type `option`.
    fn none(&mut self, option: &Type) -> Self::Value;
    /// `Some(value)` of the `Option` type `option`.
    fn some(&mut self, option: &Type, value: Self::Value) -> Self::Value;
    fn list(&mut self, list: &Type, items: Vec<Self::Value>) -> Self::Value;
    fn map(&mut self, map: &Type, entries: Vec<(Self::Value, Self::Value)>) -> Self::Value;
    fn ok(&mut self, result: &Type, value: Self::Value) -> Self::Value;
    fn err(&mut self, result: &Type, value: Self::Value) -> Self::Value;
    /// A record, with `fields` in declaration order.
    fn record(&mut self, record: &IrType, fields: Vec<Self::Value>) -> Self::Value;
    /// Variant `index` of the sum type `sum`, with its fields in order.
    fn variant(&mut self, sum: &IrType, index: usize, fields: Vec<Self::Value>) -> Self::Value;
    /// A `JsonValue`: the JSON itself.
    fn json(&mut self, json: &J) -> Self::Value;
    /// B06 — a `Decimal`, time or currency value, already parsed from
    /// its canonical text (see [`crate::text_scalar`]).
    fn text_scalar(&mut self, value: crate::text_scalar::TextScalar) -> Self::Value;
    /// A `Secret` holding `text`, or `None` to refuse it. A secret has no
    /// JSON form, so every builder refuses by default and `T.from_json`
    /// can never make one. Only the native runtime call accepts one, for
    /// the answer of a tool the runtime implements whose declared result
    /// is a secret, such as `secret(name)` (native dispatch N3).
    fn secret(&mut self, text: &str) -> Option<Self::Value> {
        let _ = text;
        None
    }
    /// A `Tensor`, already checked against its type, or `None` to refuse
    /// it: only the interpreter and native code hold tensors.
    fn tensor(&mut self, tensor: corvid_models::TensorValue) -> Option<Self::Value> {
        let _ = tensor;
        None
    }
    /// An `Embedding<m>`'s vector, already checked to hold `embeds: N`
    /// 32-bit floats, or `None` to refuse it. An embedding has no public
    /// JSON: only a built program's table rows carry one, inside the
    /// process, with the column's model (`tables::row_bridge`).
    fn embedding(&mut self, vector: corvid_models::TensorValue) -> Option<Self::Value> {
        let _ = vector;
        None
    }
    /// Release a value built for a decode that then failed.
    fn discard(&mut self, value: Self::Value) {
        drop(value);
    }
}

/// Whether `json` is a `Result` in its public form: an object with exactly
/// one of `ok` and `err`. A caller that also takes a plain value asks this
/// first, so what it leaves alone is what [`decode`] reads as a `Result`.
pub fn is_result_form(json: &J) -> bool {
    json.as_object().is_some_and(|fields| fields.contains_key("ok") != fields.contains_key("err"))
}

/// Decode `json` into a value of type `expected` using the public mapping.
pub fn decode<B: ValueBuilder>(
    json: &J,
    expected: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    unknown_fields: UnknownFields,
    builder: &mut B,
) -> Result<B::Value, JsonDecodeError> {
    Decoder { types_by_id, unknown_fields, builder, every: false, entries_in_order: false }.decode(json, expected, &mut String::new())
}

/// [`decode`], reading on past a refused field so that every refused
/// field of a record is reported, up to [`crate::MOST_REFUSED`]: the
/// first in the error, the rest in its `also`. What a server answers a
/// request with, so a person fixes a form once. Every value built for the
/// refused record is handed back to the builder, as for any failed decode.
pub fn decode_every_refusal<B: ValueBuilder>(
    json: &J,
    expected: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    unknown_fields: UnknownFields,
    builder: &mut B,
) -> Result<B::Value, JsonDecodeError> {
    Decoder { types_by_id, unknown_fields, builder, every: true, entries_in_order: false }.decode(json, expected, &mut String::new())
}

/// [`decode_every_refusal`] of one of an action's several parameters,
/// `given` being what the input's object holds under the parameter's name.
/// A parameter that was not sent is read as a record's field is: an
/// `Option` is none, and any other is refused as missing, never read as
/// `null`. Both servers read a parameter through here, so a parameter
/// left out is told it is required whichever server ran the program.
///
/// `rule` is the parameter's own `where` rule, when it has one. A value
/// that read as its type is held to it as a record's field is
/// ([`parameter_refinement_violation`]), so a caller is told its value was
/// refused, with the rule and its sentence, and the action is not called
/// with it.
pub fn decode_parameter_every_refusal<B: ValueBuilder>(
    given: Option<&J>,
    expected: &Type,
    rule: Option<&corvid_ast::Refinement>,
    types_by_id: &HashMap<DefId, &IrType>,
    unknown_fields: UnknownFields,
    builder: &mut B,
) -> Result<B::Value, JsonDecodeError> {
    let mut decoder = Decoder { types_by_id, unknown_fields, builder, every: true, entries_in_order: false };
    match given {
        Some(json) => {
            let value = decoder.decode(json, expected, &mut String::new()).map_err(|error| error.held_to("", rule))?;
            match parameter_refinement_violation(expected, rule, json) {
                Some(error) => {
                    decoder.builder.discard(value);
                    Err(decoder.sent_there(error, json, expected))
                }
                None => Ok(value),
            }
        }
        None if matches!(untainted(expected), Type::Option(_)) => Ok(decoder.builder.none(untainted(expected))),
        None => Err(JsonDecodeError::missing("", decoder.type_name(expected), PARAMETER_MISSING)),
    }
}

/// What is found where a record's field was not sent: the decoder's words,
/// and the words beside a refused form's or query's list for a field left
/// out ([`crate::refused_input::Refused::expected_and_found`]).
pub const FIELD_MISSING: &str = "no value (the field is missing)";

/// What is found where a parameter was not sent.
pub const PARAMETER_MISSING: &str = "no value (the parameter is missing)";

/// [`decode`] of an answer whose outermost value, when it is a map, comes
/// as `[key, value]` pairs in the order they were given, whatever its key
/// type: what a table's grouped stage answers (`count_by`, `sum_by`,
/// `by_key`), in the order the database gave its keys. A map keyed by
/// `String` is otherwise a JSON object, which `serde_json` here does not
/// keep in order. Only the outermost map reads pairs; a map inside it keeps
/// its public form, so nothing a person or a program sends is read
/// differently.
pub fn decode_entries_in_order<B: ValueBuilder>(
    json: &J,
    expected: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    unknown_fields: UnknownFields,
    builder: &mut B,
) -> Result<B::Value, JsonDecodeError> {
    Decoder { types_by_id, unknown_fields, builder, every: false, entries_in_order: true }.decode(json, expected, &mut String::new())
}

/// Decode JSON `text` into a value of type `expected`: the
/// `T.from_json(text)` entry point. Text that is not JSON fails at the
/// root path.
pub fn decode_text<B: ValueBuilder>(
    text: &str,
    expected: &Type,
    types_by_id: &HashMap<DefId, &IrType>,
    unknown_fields: UnknownFields,
    builder: &mut B,
) -> Result<B::Value, JsonDecodeError> {
    let sent = crate::error::read_json_text(text)?;
    sent.reading(|json| decode(json, expected, types_by_id, unknown_fields, builder))
}

struct Decoder<'a, B: ValueBuilder> {
    types_by_id: &'a HashMap<DefId, &'a IrType>,
    unknown_fields: UnknownFields,
    builder: &'a mut B,
    /// The value is a request's ([`decode_every_refusal`]): read on past a
    /// refused field, and refuse text with a NUL character in it. A stored
    /// or recorded value is read with this off, so one written before the
    /// refusal is still read.
    every: bool,
    /// The outermost map is `[key, value]` pairs, in order
    /// ([`decode_entries_in_order`]).
    entries_in_order: bool,
}

/// Refusals gathered while reading a record, the first first.
struct Refused {
    list: Vec<JsonDecodeError>,
    /// How many values the decode had refused before these.
    before: usize,
}

impl Refused {
    fn start() -> Self {
        Self { list: Vec::new(), before: crate::calc_rules::refused_so_far() }
    }

    /// Take `error` and the refusals it carries.
    fn take(&mut self, mut error: JsonDecodeError) {
        let also = std::mem::take(&mut error.also);
        let stopped = error.stopped_at_most;
        self.list.push(error);
        self.list.extend(also);
        if stopped {
            self.list.truncate(crate::MOST_REFUSED);
        }
        // What places a value passed over later among these
        // (`crate::calc_rules::PassedOver::refused_before`).
        crate::calc_rules::note_refused_so_far(self.before + self.list.len());
    }

    fn full(&self) -> bool {
        self.list.len() >= crate::MOST_REFUSED
    }

    /// The error a record's decode fails with, or `None` when nothing
    /// was refused.
    fn into_error(mut self) -> Option<JsonDecodeError> {
        if self.list.is_empty() {
            return None;
        }
        let stopped = self.list.len() >= crate::MOST_REFUSED;
        self.list.truncate(crate::MOST_REFUSED);
        let mut first = self.list.remove(0);
        first.also = self.list;
        first.stopped_at_most = stopped;
        Some(first)
    }
}

impl<B: ValueBuilder> Decoder<'_, B> {
    /// Decode `json`, the value at `path`, as `expected`. A refusal of
    /// this very value carries it ([`Decoder::sent_there`]): the one
    /// place, so every way a value is refused carries what was sent.
    fn decode(&mut self, json: &J, expected: &Type, path: &mut String) -> Result<B::Value, JsonDecodeError> {
        let here = path.len();
        self.decode_value(json, expected, path).map_err(|error| {
            if error.path.as_str() == &path[..here.min(path.len())] {
                // It is not a value of the kind this place holds, unless
                // what refused it said more.
                self.sent_there(error.not_a(Kind::of(expected, self.types_by_id)), json, expected)
            } else {
                error
            }
        })
    }

    /// `error`, a refusal of `json` read as `ty`, carrying `json` as the
    /// value that was sent, unless it must not be shown back: nothing was
    /// sent (the refusal is of a value that is not there), or `ty` is or
    /// can hold a `Secret`. A refusal that already carries its value keeps
    /// it.
    fn sent_there(&self, error: JsonDecodeError, json: &J, ty: &Type) -> JsonDecodeError {
        if error.value.is_some() || error.why == Why::Missing || corvid_ir::holds_secret(ty, self.types_by_id) {
            return error;
        }
        error.of_value(json)
    }

    fn decode_value(&mut self, json: &J, expected: &Type, path: &mut String) -> Result<B::Value, JsonDecodeError> {
        match expected {
            Type::Int => match json {
                J::Number(n) => int_of(path, json, n).map(|i| self.builder.int(i)),
                other => Err(mismatch(path, "Int", other)),
            },
            Type::Float => match json {
                J::Number(n) => float_of(path, json, n).map(|f| self.builder.float(f)),
                other => Err(mismatch(path, "Float", other)),
            },
            Type::String => match json {
                J::String(s) if self.every && holds_nul(s) => Err(with_a_nul(path, "String")),
                J::String(s) => Ok(self.builder.string(s)),
                other => Err(mismatch(path, "String", other)),
            },
            // B06 — exact text, parsed by the type's own crate.
            ty if crate::text_scalar::name(ty).is_some() => {
                let name = crate::text_scalar::name(ty).expect("checked by the guard");
                match json {
                    J::String(text) => crate::text_scalar::parse(ty, text)
                        .map(|value| self.builder.text_scalar(value))
                        .map_err(|problem| JsonDecodeError::new(path, name, format!("`{text}`: {problem}"))),
                    // A number for a `Decimal` is told to write its text.
                    other => {
                        let refused = JsonDecodeError::new(path, name, crate::text_scalar::needs_a_string(ty, other));
                        Err(match (ty, other) {
                            (Type::Decimal, J::Number(_)) => refused.because(Why::NotA(Kind::AmountAsText)),
                            _ => refused,
                        })
                    }
                }
            }
            Type::Bool => match json {
                J::Bool(b) => Ok(self.builder.bool(*b)),
                other => Err(mismatch(path, "Bool", other)),
            },
            Type::Nothing => match json {
                J::Null => Ok(self.builder.nothing()),
                other => Err(mismatch(path, "null", other)),
            },
            Type::Option(inner) => match json {
                J::Null => Ok(self.builder.none(expected)),
                other => {
                    let value = self.decode(other, inner, path)?;
                    Ok(self.builder.some(expected, value))
                }
            },
            Type::List(element) => match json {
                J::Array(items) => {
                    let mut out = Vec::with_capacity(items.len());
                    // Refusals so far. Without `every` the first one ends the decode.
                    let mut refused = Refused::start();
                    for (index, item) in items.iter().enumerate() {
                        if refused.full() {
                            break;
                        }
                        let mark = path.len();
                        path.push_str(&format!("[{index}]"));
                        let outcome = self.decode(item, element, path);
                        path.truncate(mark);
                        match outcome {
                            Ok(value) => out.push(value),
                            Err(error) if !self.every => return Err(self.discard_all(out, error)),
                            Err(error) => refused.take(error),
                        }
                    }
                    // The whole list is refused if any item is, so what was
                    // built for the others goes back to the builder.
                    if let Some(error) = refused.into_error() {
                        return Err(self.discard_all(out, error));
                    }
                    Ok(self.builder.list(expected, out))
                }
                other => Err(mismatch(path, &self.type_name(expected), other)),
            },
            Type::Map(key, item) => self.decode_map(json, expected, key, item, path),
            Type::Result(ok, err) => self.decode_result(json, expected, ok, err, path),
            // `Tainted<T>` is a `T` to the checker; taint is tracked
            // statically, not carried in the JSON.
            Type::Tainted(inner) => self.decode(json, inner, path),
            // `{"value": T, "confidence": 0.62}` (CV-6), and nothing
            // else: a bare `T` is not an uncertain value's form.
            Type::Uncertain(inner) => {
                let expected_form = "an object with `value` and `confidence`";
                let J::Object(fields) = json else {
                    return Err(JsonDecodeError::new(path, expected_form, json_kind(json)));
                };
                let (Some(value), Some(confidence)) = (fields.get("value"), fields.get("confidence")) else {
                    return Err(JsonDecodeError::new(path, expected_form, "an object without both"));
                };
                if let Some(extra) = fields.keys().find(|key| key.as_str() != "value" && key.as_str() != "confidence") {
                    let mut at = path.clone();
                    push_path_key(&mut at, extra);
                    return Err(JsonDecodeError::new(&at, expected_form, "another key").because(Why::NotAField));
                }
                // Read as a `Float` is, so a number too large or too near
                // zero to hold is not taken for the zero it was read as.
                let held = match confidence {
                    J::Number(n) => float_of(path, confidence, n).ok(),
                    _ => None,
                };
                let Some(confidence) = held.filter(|c| (0.0..=1.0).contains(c)) else {
                    let from_0_to_1 = "a number from 0 to 1";
                    return Err(JsonDecodeError::new(&path_under(path, "confidence"), from_0_to_1, json_kind(confidence))
                        .because(Why::Rule { allowed: from_0_to_1.to_string(), measured: Measured::Number, words: None }));
                };
                let mark = path.len();
                push_path_key(path, "value");
                let value = self.decode(value, inner, path);
                path.truncate(mark);
                Ok(self.builder.uncertain(value?, confidence))
            }
            Type::Struct(def_id) | Type::ImportedStruct(corvid_types::types::ImportedStructType { def_id, .. }) => {
                let ir_type = self.types_by_id.get(def_id).copied().ok_or_else(|| {
                    JsonDecodeError::new(path, "a declared type", "an unknown type identifier")
                })?;
                if ir_type.variants.is_empty() {
                    self.decode_record(json, ir_type, path)
                } else {
                    self.decode_variant(json, ir_type, path)
                }
            }
            Type::Conflict(row, _) => self.decode_variant(json, &crate::conflict_decl(row), path),
            Type::ModelOutputs(outputs) => self.decode_record(json, &crate::model_outputs_decl(outputs), path),
            // `{"element", "shape", "data"}`, held to the declared element
            // type and every fixed size.
            Type::Tensor { element, shape } => {
                let wanted = || corvid_models::tensor_type_text(*element, shape);
                refuse_a_number_too_large(path, json)?;
                let tensor = corvid_models::TensorValue::from_json(json)
                    .map_err(|problem| JsonDecodeError::new(path, wanted(), problem))?;
                if !corvid_models::tensor_fits(*element, shape, tensor.element(), &tensor.shape) {
                    let found: Vec<corvid_models::Dim> = tensor.shape.iter().map(|d| corvid_models::Dim::Fixed(*d)).collect();
                    return Err(JsonDecodeError::new(path, wanted(), corvid_models::tensor_type_text(tensor.element(), &found)));
                }
                self.builder
                    .tensor(tensor)
                    .ok_or_else(|| JsonDecodeError::new(path, "a type with a JSON form here", "a tensor, which only the interpreter holds"))
            }
            Type::JsonValue => {
                refuse_a_number_too_large(path, json)?;
                if self.every && json_holds_nul(json) {
                    return Err(with_a_nul(path, &self.type_name(expected)));
                }
                Ok(self.builder.json(json))
            }
            // A builder that accepts secrets gets the text; every other
            // decode is refused as before. The message never quotes the
            // JSON, which may be the secret.
            Type::Secret => match json {
                J::String(text) => self.builder.secret(text),
                _ => None,
            }
            .ok_or_else(|| {
                JsonDecodeError::new(path, "a type with a JSON form (`Secret` has none)", json_kind(json))
            }),
            // Only a builder of a built program's table row accepts one;
            // every other decode is refused as before.
            Type::Embedding(of) => {
                let wanted = || format!("an embedding of {} numbers", of.dimension);
                let vector = corvid_models::TensorValue::from_json(json)
                    .ok()
                    .filter(|vector| vector.shape == [u64::from(of.dimension)] && vector.element() == corvid_models::ElementType::Float32);
                match vector {
                    Some(vector) => self
                        .builder
                        .embedding(vector)
                        .ok_or_else(|| no_json_form(path, &self.type_name(&Type::Embedding(of.clone())), json)),
                    None => Err(JsonDecodeError::new(path, wanted(), json_kind(json))),
                }
            }
            Type::Grounded(_) => Err(JsonDecodeError::new(
                path,
                "a grounded value produced by a retrieval",
                "JSON text, which cannot carry verified provenance",
            )),
            other => Err(no_json_form(path, &self.type_name(other), json)),
        }
    }

    fn decode_map(
        &mut self,
        json: &J,
        expected: &Type,
        key: &Type,
        item: &Type,
        path: &mut String,
    ) -> Result<B::Value, JsonDecodeError> {
        let mut entries: Vec<(B::Value, B::Value)> = Vec::new();
        // Refusals so far. Without `every` the first one ends the decode.
        let mut refused = Refused::start();
        match (key, json) {
            (Type::String, J::Object(object)) => {
                for (name, raw) in object {
                    if refused.full() {
                        break;
                    }
                    let mark = path.len();
                    push_path_key(path, name);
                    let outcome = if self.every && holds_nul(name) { Err(with_a_nul(path, "String")) } else { self.decode(raw, item, path) };
                    path.truncate(mark);
                    match outcome {
                        Ok(value) => {
                            let key = self.builder.string(name);
                            entries.push((key, value));
                        }
                        Err(error) if !self.every => return Err(self.discard_entries(entries, error)),
                        Err(error) => refused.take(error),
                    }
                }
            }
            (_, J::Array(pairs)) if !matches!(key, Type::String) || (self.entries_in_order && path.is_empty()) => {
                for (index, pair) in pairs.iter().enumerate() {
                    if refused.full() {
                        break;
                    }
                    let mark = path.len();
                    path.push_str(&format!("[{index}]"));
                    let outcome = self.decode_pair(pair, key, item, path);
                    path.truncate(mark);
                    match outcome {
                        Ok(entry) => entries.push(entry),
                        Err(error) if !self.every => return Err(self.discard_entries(entries, error)),
                        Err(error) => refused.take(error),
                    }
                }
            }
            (_, other) => return Err(mismatch(path, &self.type_name(expected), other)),
        }
        // The whole map is refused if any entry is, so what was built for
        // the others goes back to the builder.
        if let Some(error) = refused.into_error() {
            return Err(self.discard_entries(entries, error));
        }
        Ok(self.builder.map(expected, entries))
    }

    /// One `[key, value]` pair of a map whose keys are not text, at `path`
    /// (which names the pair). A refused key and a refused value are both
    /// reported when the decode reads on past refusals.
    fn decode_pair(
        &mut self,
        pair: &J,
        key: &Type,
        item: &Type,
        path: &mut String,
    ) -> Result<(B::Value, B::Value), JsonDecodeError> {
        let J::Array(kv) = pair else {
            return Err(mismatch(path, "a [key, value] pair", pair).because(Why::NotA(Kind::Pair)));
        };
        if kv.len() != 2 {
            return Err(JsonDecodeError::new(path, "a [key, value] pair", format!("an array of length {}", kv.len())).because(Why::NotA(Kind::Pair)));
        }
        let mark = path.len();
        path.push_str("[0]");
        let decoded_key = self.decode(&kv[0], key, path);
        path.truncate(mark);
        if let Err(error) = decoded_key {
            if !self.every {
                return Err(error);
            }
            let mut refused = Refused::start();
            refused.take(error);
            path.push_str("[1]");
            let decoded_item = self.decode(&kv[1], item, path);
            path.truncate(mark);
            match decoded_item {
                Ok(value) => self.builder.discard(value),
                Err(error) => refused.take(error),
            }
            return Err(refused.into_error().expect("the key was refused"));
        }
        let decoded_key = decoded_key.expect("an error returned above");
        path.push_str("[1]");
        let decoded_item = self.decode(&kv[1], item, path);
        path.truncate(mark);
        match decoded_item {
            Ok(value) => Ok((decoded_key, value)),
            Err(error) => {
                self.builder.discard(decoded_key);
                Err(error)
            }
        }
    }

    fn decode_result(
        &mut self,
        json: &J,
        expected: &Type,
        ok: &Type,
        err: &Type,
        path: &mut String,
    ) -> Result<B::Value, JsonDecodeError> {
        let J::Object(object) = json else {
            return Err(mismatch(path, &self.type_name(expected), json));
        };
        let has_ok = object.contains_key("ok");
        let has_err = object.contains_key("err");
        let mark = path.len();
        if let Some(tag) = object.get("tag") {
            let expected_tag = if has_ok && !has_err { "\"ok\"" } else { "\"err\"" };
            let agrees = (has_ok && !has_err && tag == "ok") || (has_err && !has_ok && tag == "err");
            if !agrees && is_result_form(json) {
                push_path_key(path, "tag");
                let error = JsonDecodeError::new(path, expected_tag, tag.to_string());
                path.truncate(mark);
                return Err(error);
            }
        }
        if self.unknown_fields == UnknownFields::Reject {
            if let Some(extra) = object.keys().find(|k| !matches!(k.as_str(), "tag" | "ok" | "err")) {
                push_path_key(path, extra);
                let error = JsonDecodeError::new(path, "no field (a Result has only `ok` or `err`)", "a value").because(Why::NotAField);
                path.truncate(mark);
                return Err(error);
            }
        }
        let decoded = match (has_ok, has_err) {
            (true, false) => {
                push_path_key(path, "ok");
                let value = self.decode(&object["ok"], ok, path)?;
                self.builder.ok(expected, value)
            }
            (false, true) => {
                push_path_key(path, "err");
                let value = self.decode(&object["err"], err, path)?;
                self.builder.err(expected, value)
            }
            _ => {
                return Err(JsonDecodeError::new(
                    path,
                    "an object with exactly one of `ok` or `err`",
                    if has_ok { "both `ok` and `err`" } else { "neither `ok` nor `err`" },
                ))
            }
        };
        path.truncate(mark);
        Ok(decoded)
    }

    fn decode_record(&mut self, json: &J, ir_type: &IrType, path: &mut String) -> Result<B::Value, JsonDecodeError> {
        let J::Object(object) = json else {
            return Err(mismatch(path, &ir_type.name, json));
        };
        // Refusals so far. Without `every` the first one ends the decode.
        let mut refused = Refused::start();
        if self.unknown_fields == UnknownFields::Reject {
            for extra in object.keys().filter(|k| !ir_type.fields.iter().any(|f| f.key() == k.as_str())) {
                let mark = path.len();
                push_path_key(path, extra);
                let error = not_declared(path, &ir_type.name, extra);
                path.truncate(mark);
                if !self.every {
                    return Err(error);
                }
                refused.take(error);
                if refused.full() {
                    break;
                }
            }
        }
        let mut fields = Vec::with_capacity(ir_type.fields.len());
        for field in &ir_type.fields {
            if refused.full() {
                break;
            }
            let mark = path.len();
            // The JSON key (`@json(key:)`, B01), which is also what the
            // error path names: the sender wrote the key, not the field.
            push_path_key(path, field.key());
            let outcome = match object.get(field.key()) {
                Some(raw) => match self.decode(raw, &field.ty, path) {
                    Ok(value) => match refinement_violation_in(&ir_type.name, path, field, raw) {
                        Some(error) => {
                            self.builder.discard(value);
                            Err(self.sent_there(error, raw, &field.ty))
                        }
                        None => Ok(value),
                    },
                    // What is no value of the field's type is told what to
                    // write by the field's own rule.
                    Err(error) => Err(error.held_to(path, field.refinement.as_ref())),
                },
                // `Tainted` is transparent here too: an absent
                // `Tainted<Option<T>>` field is `None`.
                None if matches!(untainted(&field.ty), Type::Option(_)) => Ok(self.builder.none(untainted(&field.ty))),
                None => Err(JsonDecodeError::missing(path, self.type_name(&field.ty), FIELD_MISSING)),
            };
            path.truncate(mark);
            // A refusal in this field is named as a page names the field,
            // unless a record inside it already named a field of its own.
            let outcome = outcome.map_err(|error| error.in_field(&field.shown_label()));
            match outcome {
                Ok(value) => fields.push(value),
                Err(error) if !self.every => return Err(self.discard_all(fields, error)),
                Err(error) => refused.take(error),
            }
        }
        // The whole record is refused if any field is, so what was built
        // for the others goes back to the builder.
        if let Some(error) = refused.into_error() {
            return Err(self.discard_all(fields, error));
        }
        Ok(self.builder.record(ir_type, fields))
    }

    fn decode_variant(&mut self, json: &J, ir_type: &IrType, path: &mut String) -> Result<B::Value, JsonDecodeError> {
        // A choice whose options all carry no data is also read from an
        // option's name alone: `"Done"`. It is what a person, a form and a
        // model write (docs/proposals/a-plain-choice-is-its-name-in-json.md).
        // A choice with any option that carries data has one form, the
        // object, for every option.
        if let J::String(name) = json {
            if is_plain_choice(ir_type) {
                return match ir_type.variants.iter().position(|variant| variant.name == *name) {
                    Some(index) => Ok(self.builder.variant(ir_type, index, Vec::new())),
                    None => {
                        let options = crate::refusal_words::one_of(ir_type.variants.iter().map(|v| &v.name));
                        Err(JsonDecodeError::new(path, options, format!("\"{name}\"")))
                    }
                };
            }
        }
        let J::Object(object) = json else {
            return Err(mismatch(path, &ir_type.name, json));
        };
        for (key, required) in [("tag", "variant"), ("type", ir_type.name.as_str())] {
            if let Some(actual) = object.get(key) {
                if actual.as_str() != Some(required) {
                    let mark = path.len();
                    push_path_key(path, key);
                    let error = JsonDecodeError::new(path, format!("\"{required}\""), actual.to_string());
                    path.truncate(mark);
                    return Err(error);
                }
            }
        }
        let options = crate::refusal_words::one_of(ir_type.variants.iter().map(|v| &v.name));
        // At the `variant` key, the value is the option's name.
        let a_name = || Why::NotA(Kind::Choice(ir_type.variants.iter().map(|v| v.name.clone()).collect()));
        let mark = path.len();
        push_path_key(path, "variant");
        let variant_name = match object.get("variant") {
            Some(J::String(name)) => name.as_str(),
            Some(other) => return Err(mismatch(path, &options, other).because(a_name())),
            None => return Err(JsonDecodeError::missing(path, options, FIELD_MISSING)),
        };
        let Some((index, variant)) = ir_type.variants.iter().enumerate().find(|(_, v)| v.name == variant_name) else {
            return Err(JsonDecodeError::new(path, options, format!("\"{variant_name}\"")).because(a_name()));
        };
        path.truncate(mark);
        if self.unknown_fields == UnknownFields::Reject {
            if let Some(extra) = object.keys().find(|k| !matches!(k.as_str(), "tag" | "type" | "variant" | "fields")) {
                push_path_key(path, extra);
                let error = JsonDecodeError::new(path, format!("no field (a `{}` variant has no `{extra}`)", ir_type.name), "a value").because(Why::NotAField);
                path.truncate(mark);
                return Err(error);
            }
        }
        push_path_key(path, "fields");
        let payload: &[J] = match object.get("fields") {
            Some(J::Array(items)) => items,
            None => &[],
            Some(other) => return Err(mismatch(path, &format!("an array of fields for `{variant_name}`"), other).because(Why::NotA(Kind::List))),
        };
        if payload.len() != variant.fields.len() {
            return Err(JsonDecodeError::new(
                path,
                format!("{} fields for `{variant_name}`", variant.fields.len()),
                format!("{} fields", payload.len()),
            ));
        }
        let mut fields = Vec::with_capacity(payload.len());
        for (position, (raw, field)) in payload.iter().zip(&variant.fields).enumerate() {
            let field_mark = path.len();
            path.push_str(&format!("[{position}]"));
            match self.decode(raw, &field.ty, path) {
                Ok(value) => {
                    if let Some(error) = refinement_violation_in(&variant.name, path, field, raw) {
                        self.builder.discard(value);
                        let error = self.sent_there(error, raw, &field.ty).in_field(&field.shown_label());
                        return Err(self.discard_all(fields, error));
                    }
                    fields.push(value);
                }
                Err(error) => return Err(self.discard_all(fields, error.held_to(path, field.refinement.as_ref()).in_field(&field.shown_label()))),
            }
            path.truncate(field_mark);
        }
        path.truncate(mark);
        Ok(self.builder.variant(ir_type, index, fields))
    }

    fn discard_all(&mut self, values: Vec<B::Value>, error: JsonDecodeError) -> JsonDecodeError {
        for value in values {
            self.builder.discard(value);
        }
        error
    }

    fn discard_entries(&mut self, entries: Vec<(B::Value, B::Value)>, error: JsonDecodeError) -> JsonDecodeError {
        for (key, value) in entries {
            self.builder.discard(key);
            self.builder.discard(value);
        }
        error
    }

    /// A type name for messages, naming records and sum types by their
    /// declaration (`Type::display_name` renders every record as `struct`).
    fn type_name(&self, ty: &Type) -> String {
        type_name(ty, self.types_by_id)
    }
}

/// The name a refusal gives the type `ty`, with each record and choice
/// named by its declaration (`Type::display_name` alone renders every one
/// as `struct`). The decoder names a type so in `expected`, and a reader
/// of request text through [`text_type_name`].
pub fn type_name(ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> String {
    ty.display_name_with(&|id| types_by_id.get(&id).map(|declared| declared.name.clone()))
}

/// The name of the type one piece of request text is read as, for a field
/// or a parameter of type `ty`: what a refusal of that text says refused
/// it. It is the name the decoder gives when it refuses a JSON value in
/// the same place ([`type_name`]), so the two say one thing: text sent for
/// an `Option<Int>` is read as an `Int`, as the JSON value there is, and a
/// choice is named by its declaration. Both servers' readers of a form, a
/// query and `corvid act`'s flags name a type through here.
pub fn text_type_name(ty: &Type, types_by_id: &HashMap<DefId, &IrType>) -> String {
    match untainted(ty) {
        Type::Option(inner) => type_name(inner, types_by_id),
        other => type_name(other, types_by_id),
    }
}

/// A refinement failure for a field whose JSON `raw` already decoded.
/// Refinements constrain `Int`, `Decimal` and `String` fields and the length
/// of a `List` field (through `Tainted`), as the interpreter's own check does
/// (`corvid_vm::conv::refinement_breach_of`). The finding is the value as
/// JSON, so `"ab"` keeps its quotes, or a list by its length, which is what
/// the refinement measures and which stays short however large the list.
pub fn refinement_violation(path: &str, field: &IrField, raw: &J) -> Option<JsonDecodeError> {
    refinement_violation_in("", path, field, raw)
}

/// [`refinement_violation`] for a reader whose caller may have promised
/// to run calc rules itself ([`crate::leaving_calc_rules_to_the_caller`]).
/// `owner` is the record or variant that declares `field`, which a rule's
/// refusal names. A value passed over for the caller is listed for it
/// ([`crate::PassedOver`]), so its rule is run even when another value
/// fails the decode. `raw` is then the value in its public JSON form.
pub fn refinement_violation_in(owner: &str, path: &str, field: &IrField, raw: &J) -> Option<JsonDecodeError> {
    let refinement = field.refinement.as_ref()?;
    // A calc rule has to be run, and nothing here can run one
    // ([`rule_refuses`] refuses the value whatever it is), unless the
    // caller runs the rule on the decoded value, and said so (calc
    // refinements, slice 1; the interpreter checks decoded values in
    // slice 2).
    if refinement.calc().is_some() && crate::caller_checks_calc_rules() {
        crate::calc_rules::pass_over(owner, path, field, raw);
        return None;
    }
    // The refusal is named as a page names `field`, which is in hand here:
    // so a field's rule refusing a query's or a form's text names the field
    // with no word from the server that read the text.
    let refused = rule_refuses(path, &field.ty, refinement, raw)?;
    Some(carrying_what_was_sent(refused, &field.ty, raw).in_field(&field.shown_label()))
}

/// [`refinement_violation`] for one of an action's own parameters, of
/// type `ty` and held to `rule`: the refusal of `raw`, the parameter's
/// value in its public JSON form, when the rule refuses it. The one check
/// a record's field is held by, so a parameter's refusal has the rule and
/// the sentence a field's has. Its path is empty, the value being the
/// parameter itself, and it carries no label: a parameter has no `shown
/// as`, so its entry's label is made from its name.
///
/// The JSON reader of a parameter calls this itself
/// ([`decode_parameter_every_refusal`]); a reader of request text calls it
/// with the value it read, as it holds a record's field.
pub fn parameter_refinement_violation(ty: &Type, rule: Option<&corvid_ast::Refinement>, raw: &J) -> Option<JsonDecodeError> {
    let refused = rule_refuses("", ty, rule?, raw)?;
    Some(carrying_what_was_sent(refused, ty, raw))
}

/// Why `refinement` refuses a value it measures as `measured`: the reason
/// a refusal by that rule gives, whichever reader found it. A rule of the
/// program's own (a calc rule) is told in its author's words from
/// `else "..."`, when it has them, and `measured` is not read for it; a
/// built-in rule in its sentence, or its author's words.
///
/// The one place a rule's refusal is given its reason, so a page that says
/// a field's rule before anything is sent (a form's own check, a live
/// page's field) says the sentence the server's refusal says.
pub fn why_a_rule_refuses(refinement: &corvid_ast::Refinement, measured: Measured) -> Why {
    match refinement.calc() {
        Some(rule) => Why::OwnRule { words: rule.message.clone() },
        None => Why::rule(refinement, measured),
    }
}

/// The refusal of `raw`, a value of type `ty` at `path` that already read
/// as that type, when `refinement` refuses it: the one check of a
/// built-in rule, for a record's field and an action's parameter alike.
fn rule_refuses(path: &str, ty: &Type, refinement: &corvid_ast::Refinement, raw: &J) -> Option<JsonDecodeError> {
    // A calc rule has to be run, and nothing here can run one. The value
    // is refused whatever it is, saying so: never decoded unchecked.
    if let Some(rule) = refinement.calc() {
        return Some(
            JsonDecodeError::new(path, crate::calc_rule_expected(&rule.name), raw.to_string())
                .by_rule(rule.name.clone())
                .because(why_a_rule_refuses(refinement, Measured::Number)),
        );
    }
    // In words, because the caller of a route, a person at a form and a
    // model repairing its reply all read this, and none of them reads the
    // program's source.
    let expected = |measured| refinement.in_words(measured).unwrap_or_else(|| format!("a value {}", refinement.describe()));
    let refused = |measured: Measured, found: String| {
        JsonDecodeError::new(path, expected(measured), found).by_rule(refinement.describe()).because(why_a_rule_refuses(refinement, measured))
    };
    match (untainted(ty), raw) {
        // A rule on an `Option<T>` holds the value it holds, and `None`,
        // sent as `null` or left out, always passes (`Type::ruled`).
        (Type::Option(_), J::Null) => None,
        (option @ Type::Option(_), raw) => rule_refuses(path, option.ruled(), refinement, raw),
        // Read as the decoder reads it ([`int_of`]), so the rule measures
        // the number the handler is given: `-0`, which a `Value` holds as
        // the float `-0.0`, is the whole number 0. A number that is no
        // `Int` was refused before this, by the type; one that reaches
        // here all the same is refused as the type refuses it, never
        // passed unmeasured.
        (Type::Int, J::Number(n)) => match int_of(path, raw, n) {
            Ok(i) => (!refinement.admits_int(i)).then(|| refused(Measured::Number, crate::sent_json::number_as_written(raw))),
            Err(not_an_int) => Some(not_an_int),
        },
        (Type::String, J::String(s)) => (!refinement.admits_text(s)).then(|| refused(Measured::Characters, raw.to_string())),
        // A `Decimal` arrives as its text, and is compared by the digits
        // of that text, never through a float. Text that is no decimal
        // was refused before this, by the type.
        (Type::Decimal, J::String(s)) => corvid_decimal::Decimal::parse(s)
            .is_ok_and(|amount| !refinement.admits_decimal(&amount))
            .then(|| refused(Measured::Number, raw.to_string())),
        (Type::List(_), J::Array(items)) => {
            let length = items.len();
            let found = if length == 1 { "a list of 1 item".to_string() } else { format!("a list of {length} items") };
            (!refinement.admits_length(length as u64)).then(|| refused(Measured::Items, found))
        }
        _ => None,
    }
}

/// `refused`, the refusal of `raw` by the rule of a field or a parameter
/// of type `ty`, carrying `raw` as the value that was sent when that can
/// be known here to be safe to show back. This function sees no
/// declarations, so it carries a value only when the type names no
/// `Secret` and the value holds no object or list inside it: a record's
/// fields, one of which may be a `Secret`, live in its declaration. The
/// decoder, which sees declarations, carries the rest
/// ([`corvid_ir::holds_secret`]). A query's or a form's field is text or a
/// list of texts, so it is always carried.
fn carrying_what_was_sent(refused: JsonDecodeError, ty: &Type, raw: &J) -> JsonDecodeError {
    let holds_more = |json: &J| json.is_object() || json.is_array();
    let may_hold_a_record = match raw {
        J::Object(_) => true,
        J::Array(items) => items.iter().any(holds_more),
        _ => false,
    };
    if ty.mentions_secret() || may_hold_a_record {
        return refused;
    }
    refused.of_value(raw)
}

/// The refusal of the text at `path`, a place that holds `expected`, for
/// the NUL character in it.
fn with_a_nul(path: &str, expected: &str) -> JsonDecodeError {
    JsonDecodeError::new(path, expected, "text with a NUL character").because(Why::NotA(Kind::TextWithoutNul))
}

/// Whether any text or key inside `json` holds a NUL character.
fn json_holds_nul(json: &J) -> bool {
    match json {
        J::String(text) => holds_nul(text),
        J::Array(items) => items.iter().any(json_holds_nul),
        J::Object(fields) => fields.iter().any(|(name, value)| holds_nul(name) || json_holds_nul(value)),
        _ => false,
    }
}

/// `ty` without any `Tainted` wrappers; taint is tracked statically.
fn untainted(mut ty: &Type) -> &Type {
    while let Type::Tainted(inner) | Type::Uncertain(inner) = ty {
        ty = inner;
    }
    ty
}

/// Whether `ir_type` is a choice whose options all carry no data.
pub fn is_plain_choice(ir_type: &IrType) -> bool {
    !ir_type.variants.is_empty() && ir_type.variants.iter().all(|variant| variant.fields.is_empty())
}

/// The `Int` the JSON number `n`, read as `json`, is, or its refusal: the
/// one reading of a whole number from JSON, which the decoder builds the
/// value from and a rule measures, so a rule is never held on another
/// number than the one a handler is given. A number a `Value` does not
/// hold as a 64-bit integer is read from its text as it was sent, never
/// from the float it was read into, which may be another number (`1e-500`
/// reads as `0.0`) or the same one held another way (`-0` as `-0.0`).
fn int_of(path: &str, json: &J, n: &serde_json::Number) -> Result<i64, JsonDecodeError> {
    match n.as_i64() {
        Some(i) => Ok(i),
        None => int_from_text(path, &crate::sent_json::number_as_written(json)),
    }
}

/// The `Int` a JSON number written as `text` is, or its refusal, which
/// names the number as written and says what it is: a whole number
/// written with a point (`8.0`) or an exponent (`1e2`), one an `Int`
/// cannot hold, or a fraction (`1.00000000000000001`). Told so, since
/// "out of range" for `8.0` sends the reader to the wrong fix.
fn int_from_text(path: &str, text: &str) -> Result<i64, JsonDecodeError> {
    use crate::number_text::{NumberText, Written};
    let found = match crate::number_text::read(text) {
        NumberText::Whole(value, Written::Plain) => return Ok(value),
        NumberText::Whole(_, Written::WithAPoint) => format!("{text}, a whole number written with a decimal point"),
        NumberText::Whole(_, Written::WithAnExponent) => format!("{text}, a whole number written with an exponent"),
        NumberText::WholeOutOfRange => format!("the out-of-range integer {text}"),
        NumberText::Fraction | NumberText::NotANumber => format!("the fractional number {text}"),
    };
    Err(JsonDecodeError::new(path, "Int", found).because(Why::not_a_whole_number(text)))
}

/// The `Float` a JSON number `n`, read as `json`, is, or its refusal. A
/// float read as zero may have been sent as a number that is not zero
/// (`1e-500`), or as one too large to hold that was read as the stand-in
/// zero (`1e400`, [`crate::sent_json::SentJson::read`]): its text as sent
/// is read.
fn float_of(path: &str, json: &J, n: &serde_json::Number) -> Result<f64, JsonDecodeError> {
    match n.as_f64() {
        Some(f) if f == 0.0 && n.is_f64() => match crate::sent_json::number_as_sent(json) {
            Some(text) => float_from_text(path, &text),
            None => Ok(f),
        },
        Some(f) => Ok(f),
        None => Err(JsonDecodeError::new(path, "Float", format!("the number {n}"))),
    }
}

/// The refusal of the first number under `json` that was sent too large
/// to hold, at its own path under `path`, for a place that takes JSON as
/// it is (a `JsonValue`, a tensor's data), where no `Float` reads it: the
/// stand-in zero it was read as is never taken for it.
fn refuse_a_number_too_large(path: &str, json: &J) -> Result<(), JsonDecodeError> {
    let Some((inner, number)) = crate::sent_json::number_too_large_in(json) else {
        return Ok(());
    };
    let text = crate::sent_json::number_as_sent(number).unwrap_or_default();
    Err(JsonDecodeError::new(&path_under(path, &inner), "a number", format!("the number {text}, too large to hold"))
        .because(Why::NotA(Kind::NumberInRange))
        .of_value(number))
}

/// The `Float` a JSON number written as `text` is, or its refusal, which
/// names the number as written: one that is not zero but reads as zero
/// is refused, never made zero.
fn float_from_text(path: &str, text: &str) -> Result<f64, JsonDecodeError> {
    use crate::number_text::FloatText;
    let found = match crate::number_text::float(text) {
        FloatText::Holds(value) => return Ok(value),
        FloatText::TooNearZero => format!("the number {text}, too near zero to hold"),
        FloatText::TooLarge => format!("the number {text}, too large to hold"),
        FloatText::NotANumber => format!("the number {text}"),
    };
    Err(JsonDecodeError::new(path, "Float", found).because(Why::not_a_float(text)))
}

/// The refusal of `name`, sent at `path`, which `owner` (a record, or an
/// action) declares no field of: a JSON body's key, and a posted form's
/// field ([`crate::request_text::undeclared_fields`]). It is named as a
/// form would name a field of that name, and carries no value: no type
/// says what it holds, so it may be a secret sent to the wrong place.
pub(crate) fn not_declared(path: &str, owner: &str, name: &str) -> JsonDecodeError {
    JsonDecodeError::new(path, format!("no field (`{owner}` declares no `{name}`)"), "a value")
        .because(Why::NotAField)
        .in_field(&corvid_ir::readable_label::readable_label(name))
}

fn mismatch(path: &str, expected: &str, found: &J) -> JsonDecodeError {
    JsonDecodeError::new(path, expected, json_kind(found))
}

/// Add one key to the path of a value, as every refusal names it: `a.b`
/// for a plain key, `a["odd key"]` otherwise. A list item adds `[i]`.
/// The rule check names what it refuses with this too, so both say one
/// field the same way.
pub fn push_path_key(path: &mut String, key: &str) {
    let simple = !key.is_empty()
        && key.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !key.starts_with(|c: char| c.is_ascii_digit());
    if simple {
        if !path.is_empty() {
            path.push('.');
        }
        path.push_str(key);
    } else {
        path.push_str(&format!("[{}]", J::String(key.to_string())));
    }
}

/// The path of a value at `inner` within the value that sits at `place`,
/// such as a field of one parameter of several: `order.sku`, `lines[1]`,
/// or `place` alone for the value itself.
pub fn path_under(place: &str, inner: &str) -> String {
    if inner.is_empty() {
        place.to_string()
    } else if place.is_empty() {
        inner.to_string()
    } else if inner.starts_with('[') {
        format!("{place}{inner}")
    } else {
        format!("{place}.{inner}")
    }
}

/// Whether a value of `ty` itself can be read from public JSON by a decode
/// that takes no secret and builds no table row, as a request's or a job's
/// argument is read: whether [`decode`] has a reading for this type, or
/// refuses every value of it with [`no_json_form`] (or, for a grounded
/// value, as one that JSON cannot carry).
///
/// It judges the type itself, not what it holds: a `List<Ranked<Note>>`
/// has a form, since `[]` and `null` for an `Option` decode, and the
/// decoder refuses only when it reaches an item, at that item's place
/// (`found[0]`). A caller that refuses a whole argument by its type
/// refuses only what the decoder would refuse whatever was sent.
///
/// The match names every type, so a new one cannot fall through unjudged;
/// `decode/json_form_agrees.rs` holds it to what [`decode`] does.
pub fn has_json_form(ty: &Type) -> bool {
    match ty {
        Type::Int
        | Type::Float
        | Type::Decimal
        | Type::Duration
        | Type::Instant
        | Type::TimeZone
        | Type::ZonedTime
        | Type::Currency
        | Type::Locale
        | Type::Bytes
        | Type::String
        | Type::Bool
        | Type::Nothing
        | Type::Struct(_)
        | Type::ImportedStruct(_)
        | Type::Tensor { .. }
        | Type::List(_)
        | Type::Map(_, _)
        | Type::Result(_, _)
        | Type::Option(_)
        | Type::Tainted(_)
        | Type::Uncertain(_)
        | Type::Conflict(_, _)
        | Type::ModelOutputs(_)
        | Type::JsonValue => true,
        // Read only by the runtime's own calls (a secret's text) or a
        // built program's table row (an embedding); never from a request
        // or a job.
        Type::Secret | Type::Embedding(_) => false,
        // JSON cannot carry where a grounded value came from.
        Type::Grounded(_) => false,
        Type::Function { .. }
        | Type::Stream(_)
        | Type::Weak(_, _)
        | Type::Partial(_)
        | Type::ResumeToken(_)
        | Type::Upload(_)
        | Type::Page(_)
        | Type::Response(_)
        | Type::Ranked(_)
        | Type::TraceId
        | Type::DbHandle
        | Type::JsonBuilder
        | Type::JsonError
        | Type::Failure
        | Type::FailureKind
        | Type::RegexMatch
        | Type::Segment
        | Type::TextChunk
        | Type::Refused
        | Type::RouteParams(_)
        | Type::Unknown => false,
    }
}

/// The failure of decoding `json` into a value of the type named
/// `type_name`, which has no JSON form: every decoder words it this way,
/// including a compiled job runner refusing such an argument.
pub fn no_json_form(path: &str, type_name: &str, json: &J) -> JsonDecodeError {
    JsonDecodeError::new(path, format!("a type with a JSON form (`{type_name}` has none)"), json_kind(json))
}

pub(crate) fn json_kind(json: &J) -> &'static str {
    match json {
        J::Null => "null",
        J::Bool(_) => "a boolean",
        J::Number(_) => "a number",
        J::String(_) => "a string",
        J::Array(_) => "an array",
        J::Object(_) => "an object",
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod json_form_agrees;
#[cfg(test)]
mod schema_agrees;
