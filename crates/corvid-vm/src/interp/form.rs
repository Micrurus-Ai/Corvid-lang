use crate::errors::{InterpError, InterpErrorKind};
use crate::value::Value;
use corvid_ast::Span;
use corvid_ir::IrType;
use corvid_resolve::DefId;
use std::{collections::HashMap, fmt::Write};

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub(super) fn invalid_form(span: Span) -> InterpError {
    InterpError::new(InterpErrorKind::Other("form requires a declared route or action and a record of form fields".into()), span)
}

/// `form_for("POST /save", initial, label)`: a form for a declared route.
pub(super) fn render(
    target: &str,
    initial: &Value,
    label: &str,
    types: &HashMap<DefId, &IrType>,
    span: Span,
) -> Result<Value, InterpError> {
    let mut html = route_form_open(target, span)?;
    edit_fields(&mut html, initial, types, span)?;
    write!(html, "<button type=\"submit\">{}</button></form>", escape(label)).unwrap();
    Ok(Value::String(html.into()))
}

/// `address_for("GET /notes/{id}", id, values)`: the route's path with each
/// `{part}` filled from `given` in order, then its query written from the
/// record that follows them, field by field in declared order. Each value
/// is the text a form would send and the server reads back; a path part is
/// encoded so that it stays one part.
pub(super) fn address(target: &str, given: &[Value], types: &HashMap<DefId, &IrType>, span: Span) -> Result<Value, InterpError> {
    let (_, path) = target.split_once(' ').ok_or_else(|| invalid_form(span))?;
    let mut given = given.iter();
    let mut address = String::new();
    for (index, segment) in path.split('/').enumerate() {
        if index > 0 {
            address.push('/');
        }
        if segment.starts_with('{') && segment.ends_with('}') {
            let text = field_text(given.next().ok_or_else(|| invalid_form(span))?, span)?;
            // An empty part would make another path: `/notes/` is not a note.
            if text.is_empty() {
                return Err(InterpError::new(
                    InterpErrorKind::Other(format!("`address_for(\"{target}\", ...)` was given an empty `{}`, which would be the address of another page", &segment[1..segment.len() - 1])),
                    span,
                ));
            }
            address.push_str(&corvid_text::encode_url_component(&text));
        } else {
            address.push_str(segment);
        }
    }
    if let Some(values) = given.next() {
        let Value::Struct(values) = values else { return Err(invalid_form(span)) };
        let record = types.get(&values.type_id()).ok_or_else(|| invalid_form(span))?;
        for (index, field) in record.fields.iter().enumerate() {
            let text = field_text(&values.get_field(&field.name).ok_or_else(|| invalid_form(span))?, span)?;
            address.push(if index == 0 { '?' } else { '&' });
            address.push_str(&corvid_text::encode_url_component(&field.name));
            address.push('=');
            address.push_str(&corvid_text::encode_url_component(&text));
        }
    }
    Ok(Value::String(address.into()))
}

/// The opening of a form that sends to a route, written `"POST /path"`.
///
/// A form that changes something carries the reserved CSRF field, as a
/// form to an action does: a route that requires a signed-in person
/// refuses a post without the token, and a plain form has no other way to
/// send it. The page script fills the field from the `corvid_csrf` cookie
/// on submit; without the script it stays empty and such a route refuses
/// the post, which fails closed. A route that requires nobody ignores the
/// field. A form that only reads (`GET`) carries none: its fields go in
/// the address, where a token would be kept in history and logs.
fn route_form_open(target: &str, span: Span) -> Result<String, InterpError> {
    let (method, path) = target.split_once(' ').ok_or_else(|| invalid_form(span))?;
    if method.eq_ignore_ascii_case("GET") {
        return Ok(format!("<form method=\"{}\" action=\"{}\">", escape(method), escape(path)));
    }
    Ok(format!(
        "<form method=\"{}\" action=\"{}\" {}><input type=\"hidden\" name=\"{}\" value=\"\">",
        escape(method),
        escape(path),
        corvid_types::action_input::ROUTE_FORM_MARK,
        corvid_types::action_input::CSRF_FORM_FIELD
    ))
}

/// The opening of a form that posts to an action (B10-2b-5). It carries
/// the reserved CSRF field, which the page script fills from the
/// `corvid_csrf` cookie on submit; without the script the field stays
/// empty and the server refuses the post, which fails closed. The
/// `data-corvid-action` attribute is how the page script finds the form.
fn action_form_open(path: &str) -> String {
    let action = path.strip_prefix(corvid_types::action_input::ACTIONS_PATH).unwrap_or(path);
    format!(
        "<form method=\"POST\" action=\"{}\" data-corvid-action=\"{}\"><input type=\"hidden\" name=\"{}\" value=\"\">",
        escape(path),
        escape(action),
        corvid_types::action_input::CSRF_FORM_FIELD
    )
}

/// `form_for(action, initial, label)`: a form editing the action's input.
pub(super) fn render_action(
    path: &str,
    initial: &Value,
    label: &str,
    types: &HashMap<DefId, &IrType>,
    span: Span,
) -> Result<Value, InterpError> {
    let mut html = action_form_open(path);
    edit_fields(&mut html, initial, types, span)?;
    write!(html, "<button type=\"submit\">{}</button></form>", escape(label)).unwrap();
    Ok(Value::String(html.into()))
}

/// `button_for(action, value, label)`: one button that posts `value` as
/// the action's input, in hidden fields. A record travels field by
/// field; a single value travels in `field`, the action's one input.
pub(super) fn render_action_button(
    path: &str,
    value: &Value,
    label: &str,
    field: &str,
    types: &HashMap<DefId, &IrType>,
    span: Span,
) -> Result<Value, InterpError> {
    let mut html = action_form_open(path);
    if field.is_empty() {
        let Value::Struct(values) = value else { return Err(invalid_form(span)) };
        let record = types.get(&values.type_id()).ok_or_else(|| invalid_form(span))?;
        for field in &record.fields {
            let text = field_text(&values.get_field(&field.name).ok_or_else(|| invalid_form(span))?, span)?;
            write!(html, "<input type=\"hidden\" name=\"{}\" value=\"{}\">", escape(&field.name), escape(&text)).unwrap();
        }
    } else {
        let text = field_text(value, span)?;
        write!(html, "<input type=\"hidden\" name=\"{}\" value=\"{}\">", escape(field), escape(&text)).unwrap();
    }
    write!(html, "<button type=\"submit\">{}</button></form>", escape(label)).unwrap();
    Ok(Value::String(html.into()))
}

/// A form value as the server reads it back: the text
/// `text_parameters::query_field_shape` decodes.
fn field_text(value: &Value, span: Span) -> Result<String, InterpError> {
    Ok(match value {
        Value::String(s) => s.to_string(),
        Value::Int(n) => n.to_string(),
        Value::Float(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Enum(e) => e.variant_name().to_string(),
        // The exact text the type's own parser reads back.
        Value::Decimal(d) => d.to_string(),
        Value::Instant(i) => i.to_string(),
        _ => return Err(invalid_form(span)),
    })
}

/// One labelled control per field of `initial`, holding its value.
fn edit_fields(html: &mut String, initial: &Value, types: &HashMap<DefId, &IrType>, span: Span) -> Result<(), InterpError> {
    let Value::Struct(values) = initial else { return Err(invalid_form(span)) };
    let record = types.get(&values.type_id()).ok_or_else(|| invalid_form(span))?;
    for field in &record.fields {
        let value = values.get_field(&field.name).ok_or_else(|| invalid_form(span))?;
        control(html, &field.name, Held::Value(&value), &field.ty, field.refinement.as_ref(), None, types, span)?;
    }
    Ok(())
}

/// One field of a form drawn again after a refusal: its name, its declared
/// type and the rule declared on it.
pub struct FormField<'a> {
    pub name: &'a str,
    pub ty: &'a corvid_types::Type,
    pub rule: Option<&'a corvid_ast::Refinement>,
}

/// A form posted to the action at `path` and refused, drawn again
/// (docs/proposals/a-refused-form-comes-back.md, slice 2): the same
/// controls `form_for` draws, each holding the text that was sent in
/// `given`, and each field named in `refused` (`(field, sentence)`)
/// marked, tied to its sentence written below it, and the first of them
/// focused. The button says `label`.
///
/// `None` when a field has a type no form control holds, so the caller
/// answers as it would without the form.
pub fn refused_action_form(
    path: &str,
    fields: &[FormField<'_>],
    given: &HashMap<String, Vec<String>>,
    refused: &[(String, String)],
    label: &str,
    types: &HashMap<DefId, &IrType>,
) -> Option<String> {
    let span = Span::default();
    let mut html = action_form_open(path);
    let first = fields.iter().find(|field| refused.iter().any(|(name, _)| name == field.name)).map(|field| field.name);
    for field in fields {
        let held = match given.get(field.name).and_then(|texts| texts.first()) {
            Some(text) => Held::Text(text),
            None => Held::Blank,
        };
        let note = refused
            .iter()
            .find(|(name, _)| name == field.name)
            .map(|(_, sentence)| Refused { sentence, first: first == Some(field.name) });
        control(&mut html, field.name, held, field.ty, field.rule, note, types, span).ok()?;
    }
    write!(html, "<button type=\"submit\">{}</button></form>", escape(label)).unwrap();
    Some(html)
}

/// `form_for(target, label)`: the form for `record` with nothing filled
/// in. A route's form opens as [`render`] opens it and an action's as
/// [`render_action`] does; the controls come from the record's declared
/// fields, so no value of the record is needed. A record with a refined
/// field has no valid empty value, and still has a blank form.
pub(super) fn render_blank(
    target: &str,
    record: DefId,
    label: &str,
    for_action: bool,
    types: &HashMap<DefId, &IrType>,
    span: Span,
) -> Result<Value, InterpError> {
    let mut html = if for_action {
        action_form_open(target)
    } else {
        route_form_open(target, span)?
    };
    let record = types.get(&record).ok_or_else(|| invalid_form(span))?;
    for field in &record.fields {
        control(&mut html, &field.name, Held::Blank, &field.ty, field.refinement.as_ref(), None, types, span)?;
    }
    write!(html, "<button type=\"submit\">{}</button></form>", escape(label)).unwrap();
    Ok(Value::String(html.into()))
}

/// One labelled control for a field of type `ty`: holding `value`, or
/// blank. The one place a field becomes a control, for both forms.
///
/// A blank number, `Bool` or variant has no empty value to send, so its
/// control is `required`, and a blank choice opens on an empty option
/// that cannot be chosen, so no value is picked on the person's behalf.
/// Blank text is sent as written; the server checks it as any input.
///
/// The label is the field's name as a person reads it (`due_date` is
/// "Due date"). A rule declared on the field reaches the control where
/// the browser's check is exactly the server's: text that must not be
/// empty is `required` with its least length, and a number's range is
/// its `min` and `max`. The server checks every value again.
/// The most characters a line of text is taken to hold. A text field
/// that allows more is drawn as a box that grows.
const ONE_LINE: u64 = 100;

/// The mark on a text box that grows with what is written in it, for the
/// page's look and its script.
const GROWS: &str = "data-corvid-grows";

/// What a control holds: a value of the record, the text a person sent
/// that was refused, or nothing.
#[derive(Clone, Copy)]
enum Held<'a> {
    Value(&'a Value),
    Text(&'a str),
    Blank,
}

/// A refused field's control: the sentence that says why, and whether it
/// is the first refused field, where focus starts.
struct Refused<'a> {
    sentence: &'a str,
    first: bool,
}

/// What kind of control a field is.
enum Kind {
    Text,
    Int,
    Float,
    Truth,
    Choice(Vec<String>),
    Decimal,
    Instant,
}

#[allow(clippy::too_many_arguments)]
fn control(
    html: &mut String,
    field: &str,
    held: Held<'_>,
    ty: &corvid_types::Type,
    rule: Option<&corvid_ast::Refinement>,
    refused: Option<Refused<'_>>,
    types: &HashMap<DefId, &IrType>,
    span: Span,
) -> Result<(), InterpError> {
    use corvid_runtime::browser_answers::{REFUSED_FIELD_ID, REFUSED_SENTENCE_ID};
    use corvid_types::Type;
    let name = escape(field);
    write!(html, "<label>{}", escape(&readable_label(field))).unwrap();
    // No `maxlength`: a browser counts UTF-16 units where Corvid counts
    // characters, so it would refuse text the server accepts.
    // Text that must not be blank is held by the browser too: a field's
    // `pattern` must be the whole of what is typed, so the one pattern is
    // wrapped. A box of several lines has no `pattern`, which HTML defines
    // on a one-line field only; the server's check is the one that decides
    // either way.
    let (text_rule, one_line_pattern) = match rule {
        Some(rule) if rule.refuses_blank() => (
            format!(" required minlength=\"{}\"", rule.length_bounds().map_or(1, |(min, _)| min.max(1))),
            format!(" pattern=\"[\\s\\S]*{}[\\s\\S]*\"", corvid_ast::NOT_BLANK_PATTERN),
        ),
        Some(corvid_ast::Refinement::LenBetween { min, .. }) if *min >= 1 => (format!(" required minlength=\"{min}\""), String::new()),
        _ => (String::new(), String::new()),
    };
    let number_rule = match rule {
        Some(corvid_ast::Refinement::Between { min, max }) => format!(" min=\"{min}\" max=\"{max}\""),
        _ => String::new(),
    };
    // Text that may run past a line is written in a box that grows with
    // it, so the whole of it stays in view. A field's own rule says which:
    // one that allows more than `ONE_LINE` characters. The page's look
    // sizes the box to its text, and the page script sends on Enter.
    let long = rule.and_then(corvid_ast::Refinement::length_bounds).is_some_and(|(_, max)| max > ONE_LINE);
    // A refused field is marked refused, tied to the sentence that says
    // why, and the first one is where focus starts, so a keyboard and a
    // screen reader arrive at what to fix.
    let marks = match &refused {
        Some(refused) => format!(
            " id=\"{REFUSED_FIELD_ID}{name}\" aria-invalid=\"true\" aria-describedby=\"{REFUSED_SENTENCE_ID}{name}\"{}",
            if refused.first { " autofocus" } else { "" }
        ),
        None => String::new(),
    };
    let text = |html: &mut String, held: Option<&str>| {
        if long {
            // The line end after the tag is dropped by a browser; without
            // it, text that itself starts with one would lose it.
            write!(html, "<textarea rows=\"1\" {GROWS}{text_rule}{marks} name=\"{name}\">\n{}</textarea>", escape(held.unwrap_or_default())).unwrap()
        } else if let Some(held) = held {
            write!(html, "<input{text_rule}{one_line_pattern}{marks} name=\"{name}\" value=\"{}\">", escape(held)).unwrap()
        } else {
            write!(html, "<input{text_rule}{one_line_pattern}{marks} name=\"{name}\">").unwrap()
        }
    };
    let variants = |id: &DefId| -> Result<Vec<String>, InterpError> {
        let declared = types.get(id).filter(|declared| !declared.variants.is_empty()).ok_or_else(|| invalid_form(span))?;
        Ok(declared.variants.iter().map(|variant| variant.name.clone()).collect())
    };
    // What the control is: a value held says what it is; text that was
    // sent, or nothing, is drawn as the field's declared type.
    let kind = match held {
        Held::Value(value) => match value {
            Value::String(_) => Kind::Text,
            Value::Int(_) => Kind::Int,
            Value::Float(_) => Kind::Float,
            Value::Bool(_) => Kind::Truth,
            // A type of plain variants: one option per variant, by name.
            Value::Enum(e) => Kind::Choice(variants(&e.type_id())?),
            Value::Decimal(_) => Kind::Decimal,
            Value::Instant(_) => Kind::Instant,
            _ => return Err(invalid_form(span)),
        },
        Held::Text(_) | Held::Blank => match ty {
            Type::String => Kind::Text,
            Type::Int => Kind::Int,
            Type::Float => Kind::Float,
            Type::Bool => Kind::Truth,
            Type::Struct(id) => Kind::Choice(variants(id)?),
            Type::Decimal => Kind::Decimal,
            Type::Instant => Kind::Instant,
            _ => return Err(invalid_form(span)),
        },
    };
    let held = match held {
        Held::Value(value) => Some(field_text(value, span)?),
        Held::Text(text) => Some(text.to_string()),
        Held::Blank => None,
    };
    let value = held.as_deref().map(|held| format!(" value=\"{}\"", escape(held))).unwrap_or_default();
    match kind {
        Kind::Text => text(html, held.as_deref()),
        Kind::Int => write!(html, "<input required type=\"number\" step=\"1\"{number_rule}{marks} name=\"{name}\"{value}>").unwrap(),
        Kind::Float => write!(html, "<input required type=\"number\" step=\"any\"{marks} name=\"{name}\"{value}>").unwrap(),
        Kind::Truth => choice(html, &name, &["true".to_string(), "false".to_string()], held.as_deref(), &marks),
        Kind::Choice(options) => choice(html, &name, &options, held.as_deref(), &marks),
        // Exact text. A `Decimal` is not a `type="number"` control, which
        // may rewrite what was typed; the pattern only saves a round trip,
        // and the server reads the text with the `Decimal` parser.
        Kind::Decimal => write!(html, "<input required {DECIMAL_CONTROL}{marks} name=\"{name}\"{value}>").unwrap(),
        // An `Instant` is written with its offset, so the form never
        // guesses a time zone for the person.
        Kind::Instant => write!(html, "<input required {INSTANT_CONTROL}{marks} name=\"{name}\"{value}>").unwrap(),
    }
    html.push_str("</label>");
    if let Some(refused) = refused {
        write!(html, "<p id=\"{REFUSED_SENTENCE_ID}{name}\" class=\"corvid-refused\">{}</p>", escape(refused.sentence)).unwrap();
    }
    Ok(())
}

// A field's name as a person reads it: `due_date` is "Due date". The one
// rule, shared with the pages about an action.
use corvid_runtime::readable_label::readable_label;

/// A `Decimal` control: a numeric keypad on a phone, and digits with an
/// optional point.
const DECIMAL_CONTROL: &str = r#"inputmode="decimal" pattern="-?[0-9]+(\.[0-9]+)?""#;

/// An `Instant` control: text, showing the form the time is written in.
const INSTANT_CONTROL: &str = "placeholder=\"2026-01-31T09:30:00Z\"";

/// A choice among `options`, opened on `chosen`, or on nothing: an empty
/// first option that cannot be chosen, in a control that must be. Text
/// that names no option (a refused value sent back) opens on nothing, so
/// no option is picked on the person's behalf. `marks` are a refused
/// field's attributes.
fn choice(html: &mut String, name: &str, options: &[String], chosen: Option<&str>, marks: &str) {
    let chosen = chosen.filter(|chosen| options.iter().any(|option| option == chosen));
    match chosen {
        Some(_) => write!(html, "<select{marks} name=\"{name}\">").unwrap(),
        None => write!(html, "<select required{marks} name=\"{name}\"><option value=\"\" selected disabled></option>").unwrap(),
    }
    for option in options {
        let selected = if chosen == Some(option.as_str()) { " selected" } else { "" };
        write!(html, "<option{selected}>{}</option>", escape(option)).unwrap();
    }
    html.push_str("</select>");
}

pub(super) fn browser_fields(
    initial: &Value,
    types: &HashMap<DefId, &IrType>,
    span: Span,
) -> Result<Value, InterpError> {
    let mut fields = Vec::new();
    collect_browser_fields(initial, types, span, "", &mut fields)?;
    Ok(Value::Map(crate::value::MapValue::new(fields)))
}

fn collect_browser_fields(
    initial: &Value,
    types: &HashMap<DefId, &IrType>,
    span: Span,
    prefix: &str,
    fields: &mut Vec<(Value, Value)>,
) -> Result<(), InterpError> {
    use crate::value::ListValue;
    let invalid = || {
        InterpError::new(
            InterpErrorKind::Other("expected a bounded integer record for browser state".into()),
            span,
        )
    };
    let Value::Struct(values) = initial else {
        return Err(invalid());
    };
    let record = types.get(&values.type_id()).ok_or_else(invalid)?;
    for field in &record.fields {
        let path = format!("{prefix}{}", field.name);
        let value = values.get_field(&field.name).ok_or_else(invalid)?;
        let row = match value {
            Value::Struct(_) => {
                collect_browser_fields(&value, types, span, &format!("{path}."), fields)?;
                continue;
            }
            Value::Int(n) => {
                let Some(corvid_ast::Refinement::Between { min, max }) = field.refinement else {
                    return Err(invalid());
                };
                vec![
                    "integer".into(),
                    n.to_string(),
                    min.to_string(),
                    max.to_string(),
                ]
            }
            value => {
                use serde_json::json;
                let (schema, initial) = match value {
                    Value::String(s) => {
                        let mut schema = json!({"type":"string"});
                        if let Some((min, max)) = field.refinement.as_ref().and_then(corvid_ast::Refinement::length_bounds) {
                            schema["minLength"] = json!(min);
                            schema["maxLength"] = json!(max);
                        }
                        if field.refinement.as_ref().is_some_and(corvid_ast::Refinement::refuses_blank) {
                            schema["pattern"] = json!(corvid_ast::NOT_BLANK_PATTERN);
                        }
                        (schema, json!(s.as_ref()))
                    }
                    Value::Bool(b) => (json!({"type":"boolean"}), json!(b)),
                    Value::Enum(e) => {
                        let choice = types.get(&e.type_id()).ok_or_else(invalid)?;
                        let names: Vec<_> = choice.variants.iter().map(|v| &v.name).collect();
                        (
                            json!({"type":"string","enum":names}),
                            json!(e.variant_name()),
                        )
                    }
                    _ => return Err(invalid()),
                };
                vec![
                    "field".into(),
                    json!({"name":path,"schema":schema,"value":initial}).to_string(),
                ]
            }
        };
        fields.push((
            Value::String(path.into()),
            Value::List(ListValue::new(
                row.into_iter().map(|text| Value::String(text.into())),
            )),
        ));
    }
    Ok(())
}
