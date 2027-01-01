//! Forms for a person to use an application's routes and actions:
//! `form_for`, `button_for`, `address_for` and the fields a page script
//! reads. One drawing for every tier that runs a program: the
//! interpreter calls it with a value's public JSON, and a built program
//! calls it with the public JSON native code writes, so the two draw the
//! same controls byte for byte (docs/proposals/forms-in-native-code.md).
//!
//! A value's text in a control is the request text a server reads back
//! (`json_request_text`, the reverse of the reading both servers do), so
//! no second mapping from a value to text is written here. What kind of
//! control a field is comes from the field's declared type.

use crate::browser_answers::{REFUSED_FIELD_ID, REFUSED_SENTENCE_ID};
use crate::readable_label::readable_label;
use corvid_ir::IrType;
use corvid_public_json::request_text::json_request_text;
use corvid_public_json::text_scalar::decimal_pattern;
use corvid_resolve::DefId;
use corvid_types::Type;
use serde_json::{json, Value as J};
use std::{collections::HashMap, fmt::Write};

/// The declared types a form reads, by id.
pub type Types<'a> = HashMap<DefId, &'a IrType>;

/// Why a form could not be drawn, when its target or value is not one.
pub const INVALID_FORM: &str = "form requires a declared route or action and a record of form fields";

/// Why the fields a page script reads could not be listed.
pub const INVALID_BROWSER_STATE: &str = "expected a bounded integer record for browser state";

fn invalid() -> String {
    INVALID_FORM.to_string()
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `form_for("POST /save", initial, label)`: a form for a declared route,
/// one labelled control per field of the record `record`, holding the
/// field's value in `initial`. `number` is the number the compiler gave
/// this `form_for` call ([`numbered`]).
pub fn route_form(target: &str, record: DefId, initial: &J, label: &str, number: Option<u32>, types: &Types<'_>) -> Result<String, String> {
    let mut html = numbered(route_form_open(target)?, target, number);
    edit_fields(&mut html, record, initial, types)?;
    write!(html, "<button type=\"submit\">{}</button></form>", escape(label)).unwrap();
    Ok(html)
}

/// `form_for(action, initial, label)`: a form editing the action's input.
pub fn action_form(path: &str, record: DefId, initial: &J, label: &str, number: Option<u32>, types: &Types<'_>) -> Result<String, String> {
    let mut html = numbered(action_form_open(path), "POST", number);
    edit_fields(&mut html, record, initial, types)?;
    write!(html, "<button type=\"submit\">{}</button></form>", escape(label)).unwrap();
    Ok(html)
}

/// `address_for("GET /notes/{id}", id, values)`: the route's path with
/// each `{part}` filled from `given` in order, then its query written
/// from the record that follows them, field by field in declared order.
/// Each value comes with its type. Each is the text a form would send
/// and the server reads back; a path part is encoded so that it stays
/// one part.
pub fn route_address(target: &str, given: &[(Type, J)], types: &Types<'_>) -> Result<String, String> {
    let (_, path) = target.split_once(' ').ok_or_else(invalid)?;
    let mut given = given.iter();
    let mut address = String::new();
    for (index, segment) in path.split('/').enumerate() {
        if index > 0 {
            address.push('/');
        }
        if segment.starts_with('{') && segment.ends_with('}') {
            let (ty, value) = given.next().ok_or_else(invalid)?;
            let text = field_text(ty, value, types)?;
            // An empty part would make another path: `/notes/` is not a note.
            if text.is_empty() {
                return Err(format!(
                    "`address_for(\"{target}\", ...)` was given an empty `{}`, which would be the address of another page",
                    &segment[1..segment.len() - 1]
                ));
            }
            address.push_str(&corvid_text::encode_url_component(&text));
        } else {
            address.push_str(segment);
        }
    }
    if let Some((ty, values)) = given.next() {
        let record = corvid_ir::declared_type(ty, types).ok_or_else(invalid)?;
        for (index, field) in record.fields.iter().enumerate() {
            let text = field_text(&field.ty, values.get(field.key()).ok_or_else(invalid)?, types)?;
            address.push(if index == 0 { '?' } else { '&' });
            address.push_str(&corvid_text::encode_url_component(field.key()));
            address.push('=');
            address.push_str(&corvid_text::encode_url_component(&text));
        }
    }
    if given.next().is_some() {
        return Err(invalid());
    }
    Ok(address)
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
fn route_form_open(target: &str) -> Result<String, String> {
    let (method, path) = target.split_once(' ').ok_or_else(invalid)?;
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

/// The opening of a form that posts to an action. It carries the
/// reserved CSRF field, which the page script fills from the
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

/// `button_for(action, value, label)`: one button that posts `value` (of
/// type `ty`) as the action's input, in hidden fields. A record travels
/// field by field when `field` is empty; a single value travels in
/// `field`, the action's one input.
pub fn action_button(path: &str, ty: &Type, value: &J, label: &str, field: &str, types: &Types<'_>) -> Result<String, String> {
    let mut html = action_form_open(path);
    if field.is_empty() {
        let record = corvid_ir::declared_type(ty, types).ok_or_else(invalid)?;
        for field in &record.fields {
            let text = field_text(&field.ty, value.get(field.key()).ok_or_else(invalid)?, types)?;
            write!(html, "<input type=\"hidden\" name=\"{}\" value=\"{}\">", escape(field.key()), escape(&text)).unwrap();
        }
    } else {
        let text = field_text(ty, value, types)?;
        write!(html, "<input type=\"hidden\" name=\"{}\" value=\"{}\">", escape(field), escape(&text)).unwrap();
    }
    write!(html, "<button type=\"submit\">{}</button></form>", escape(label)).unwrap();
    Ok(html)
}

/// A value of type `ty` as the server reads it back: the text
/// `text_parameters::query_field_shape` decodes. Only a type a control
/// holds has one; any other (a record, a list, a secret) refuses.
fn field_text(ty: &Type, value: &J, types: &Types<'_>) -> Result<String, String> {
    kind(ty.ruled(), types)?;
    // An `Option` that holds nothing is an empty control, which the server
    // reads back as `None` (`request_text::field_texts`).
    if matches!(ty, Type::Option(_)) && value.is_null() {
        return Ok(String::new());
    }
    json_request_text(value).ok_or_else(invalid)
}

/// One labelled control per field of `record`, holding its value.
fn edit_fields(html: &mut String, record: DefId, initial: &J, types: &Types<'_>) -> Result<(), String> {
    let record = types.get(&record).ok_or_else(invalid)?;
    let initial = initial.as_object().ok_or_else(invalid)?;
    for field in &record.fields {
        let value = initial.get(field.key()).ok_or_else(invalid)?;
        let text = field_text(&field.ty, value, types)?;
        control(html, &FormField::from(field), Some(&text), None, types)?;
    }
    Ok(())
}

/// One field of a form: its name, what its control sends it as (its JSON
/// key, which both servers read a form by), its declared type and the rule
/// declared on it.
pub struct FormField<'a> {
    pub label: Option<&'a str>,
    pub name: &'a str,
    pub sent_as: &'a str,
    pub ty: &'a Type,
    pub rule: Option<&'a corvid_ast::Refinement>,
}

impl<'a> From<&'a corvid_ir::IrField> for FormField<'a> {
    fn from(field: &'a corvid_ir::IrField) -> Self {
        Self { name: &field.name, sent_as: field.key(), label: field.label.as_deref(), ty: &field.ty, rule: field.refinement.as_ref() }
    }
}

impl<'a> FormField<'a> {
    /// An action's own input parameter as a field of its form: its name,
    /// its type and the `where` rule written on it, so its control is drawn
    /// as a record's field with the same rule is. A parameter has no
    /// `shown as`, so its label is made from its name.
    pub fn parameter(name: &'a str, ty: &'a Type, rule: Option<&'a corvid_ast::Refinement>) -> Self {
        Self { name, sent_as: name, label: None, ty, rule }
    }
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
    types: &Types<'_>,
) -> Option<String> {
    refused_form(FormTarget::Action(path), fields, given, refused, label, None, None, types)
}

/// Where a form posts: an action at its path (`/actions/add_card`), or a
/// route by its method and path (`POST /books`), as `form_for` names it.
/// A route's may carry the query the form was posted with (`POST
/// /books?shelf=3`): a form drawn again posts to that address, and it is
/// still the route's form.
#[derive(Clone, Copy, Debug)]
pub enum FormTarget<'a> {
    Action(&'a str),
    Route(&'a str),
}

impl FormTarget<'_> {
    /// The form's opening tag, as `form_for` opens it for this target.
    fn open(self) -> Option<String> {
        match self {
            FormTarget::Action(path) => Some(action_form_open(path)),
            FormTarget::Route(target) => route_form_open(target).ok(),
        }
    }

    /// Whether the compiled program's form `declared` posts here.
    pub fn is(self, declared: &corvid_ir::IrFormTarget) -> bool {
        match (self, declared) {
            (FormTarget::Action(path), corvid_ir::IrFormTarget::Action(declared)) => path == declared,
            (FormTarget::Route(target), corvid_ir::IrFormTarget::Route(declared)) => target.split('?').next() == Some(declared.as_str()),
            _ => false,
        }
    }
}

/// The hidden field a form says which `form_for` call drew it in: the
/// number the compiler gave that call. The server finds the form's own
/// button by it when the form is refused
/// (docs/proposals/a-refused-form-keeps-its-buttons-words.md).
fn form_number_field(number: u32) -> String {
    format!("<input type=\"hidden\" name=\"{}\" value=\"{number}\">", corvid_types::action_input::FORM_NUMBER_FIELD)
}

/// `opened`, a form's opening, carrying its `number` when it has one and
/// posts: the server reads it back to give a refused form its own button.
/// A `GET` form (`target` is `GET ...`) sends its fields in the address,
/// and a refused query is answered in JSON, so it carries none.
fn numbered(mut opened: String, target: &str, number: Option<u32>) -> String {
    let gets = target.split_once(' ').map_or(target, |(method, _)| method).eq_ignore_ascii_case("GET");
    if let (Some(number), false) = (number, gets) {
        opened.push_str(&form_number_field(number));
    }
    opened
}

/// [`refused_action_form`] for either target: an action's form or a
/// route's, drawn again by the one loop that marks refused fields.
/// `number` is the form's own, when the post named a form of the program
/// that posts to `target`: the form drawn again says it too, so it keeps
/// its button when it is refused a second time.
///
/// `back` is the page the form first came from. The form drawn again says
/// it in a hidden field ([`corvid_types::action_input::FORM_BACK_FIELD`]),
/// because it is drawn at the address it posts to, which is no page to
/// return to once it is accepted (`crate::browser_answers::back_of`). A
/// form that only reads (`GET`) sends its fields in the address and
/// carries none.
#[allow(clippy::too_many_arguments)]
pub fn refused_form(
    target: FormTarget<'_>,
    fields: &[FormField<'_>],
    given: &HashMap<String, Vec<String>>,
    refused: &[(String, String)],
    label: &str,
    number: Option<u32>,
    back: Option<&str>,
    types: &Types<'_>,
) -> Option<String> {
    let mut html = target.open()?;
    if let Some(number) = number {
        html.push_str(&form_number_field(number));
    }
    let reads_only = matches!(target, FormTarget::Route(route) if route.split_once(' ').map_or(route, |(method, _)| method).eq_ignore_ascii_case("GET"));
    if let (Some(back), false) = (back, reads_only) {
        write!(html, "<input type=\"hidden\" name=\"{}\" value=\"{}\">", corvid_types::action_input::FORM_BACK_FIELD, escape(back)).unwrap();
    }
    let first = fields.iter().find(|field| refused.iter().any(|(name, _)| name == field.sent_as)).map(|field| field.sent_as);
    for field in fields {
        // The text a person sent is held exactly as typed: a refused
        // `four` in a number field has no value, and comes back as `four`.
        let held = given.get(field.sent_as).and_then(|texts| texts.first()).map(String::as_str);
        let note = refused
            .iter()
            .find(|(name, _)| name == field.sent_as)
            .map(|(_, sentence)| Refused { sentence, first: first == Some(field.sent_as) });
        control(&mut html, field, held, note, types).ok()?;
    }
    write!(html, "<button type=\"submit\">{}</button></form>", escape(label)).unwrap();
    Some(html)
}

/// `form_for(target, label)`: the form for `record` with nothing filled
/// in. A route's form opens as [`route_form`] opens it and an action's as
/// [`action_form`] does; the controls come from the record's declared
/// fields, so no value of the record is needed. A record with a refined
/// field has no valid empty value, and still has a blank form.
pub fn blank_form(target: &str, record: DefId, label: &str, for_action: bool, number: Option<u32>, types: &Types<'_>) -> Result<String, String> {
    let mut html = if for_action { numbered(action_form_open(target), "POST", number) } else { numbered(route_form_open(target)?, target, number) };
    let record = types.get(&record).ok_or_else(invalid)?;
    for field in &record.fields {
        control(&mut html, &FormField::from(field), None, None, types)?;
    }
    write!(html, "<button type=\"submit\">{}</button></form>", escape(label)).unwrap();
    Ok(html)
}

/// The most characters a line of text is taken to hold. A text field
/// that allows more is drawn as a box that grows.
const ONE_LINE: u64 = 100;

/// The mark on a text box that grows with what is written in it, for the
/// page's look and its script.
const GROWS: &str = "data-corvid-grows";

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

/// The control a field of declared type `ty` is drawn as, or a refusal
/// for a type no control holds.
fn kind(ty: &Type, types: &Types<'_>) -> Result<Kind, String> {
    Ok(match ty {
        Type::String => Kind::Text,
        Type::Int => Kind::Int,
        Type::Float => Kind::Float,
        Type::Bool => Kind::Truth,
        // A type of plain variants: one option per variant, by name. One
        // imported from another module is found by its id in the merged
        // program, as a record of this module is.
        Type::Struct(_) | Type::ImportedStruct(_) => {
            let declared = corvid_ir::declared_type(ty, types).filter(|declared| !declared.variants.is_empty()).ok_or_else(invalid)?;
            Kind::Choice(declared.variants.iter().map(|variant| variant.name.clone()).collect())
        }
        Type::Decimal => Kind::Decimal,
        Type::Instant => Kind::Instant,
        _ => return Err(invalid()),
    })
}

/// One labelled control for a field of type `ty`: holding the text
/// `held`, or blank. The one place a field becomes a control, for every
/// form.
///
/// A blank number, `Bool` or variant has no empty value to send, so its
/// control is `required`, and a blank choice opens on an empty option
/// that cannot be chosen, so no value is picked on the person's behalf.
/// Blank text is sent as written; the server checks it as any input.
///
/// The label is the field's name as a person reads it (`due_date` is
/// "Due date"). A rule declared on the field reaches the control where
/// the browser's check is exactly the server's: text that must not be
/// empty is `required` with its least length, text held to a length or
/// to not being blank carries the pattern that says so ([`corvid_public_json::text_pattern`]),
/// a rule of the program's own that refuses empty text is `required`,
/// and an `Int`'s range is its `min` and `max`. A `Decimal`'s range is not drawn: its control is
/// exact text, which HTML's `min` and `max` do not apply to, so the
/// browser checks the shape of what is typed and the server the range.
/// A `Decimal`'s places are part of that shape, so `at_most_places(n)`
/// is drawn: the control's `pattern` takes no more digits after the point.
/// The server checks every value again. When the browser refuses, it says
/// the sentence the server would ([`said_before_sending`]).
///
/// An `Option` of a type is that type's control, never `required`, as it
/// may be left empty, which the server reads as `None`. Its rule is drawn
/// as the type's is: a browser checks `minlength`, `min`, `max` and
/// `pattern` only on a control that holds something, which is exactly a
/// rule on an `Option` (`Type::ruled`). A choice opens on an empty option
/// that can be chosen.
fn control(
    html: &mut String,
    declared: &FormField<'_>,
    held: Option<&str>,
    refused: Option<Refused<'_>>,
    types: &Types<'_>,
) -> Result<(), String> {
    let FormField { name: field, sent_as, label, ty, rule } = *declared;
    let optional = matches!(ty, Type::Option(_));
    let required = if optional { "" } else { " required" };
    let kind = kind(ty.ruled(), types)?;
    let name = escape(sent_as);
    write!(html, "<label>{}", escape(&label.map(str::to_owned).unwrap_or_else(|| readable_label(field)))).unwrap();
    // Text that must not be empty is `required`, with its least length.
    let text_rule = match rule {
        Some(rule) if rule.refuses_blank() => format!("{required} minlength=\"{}\"", rule.length_bounds().map_or(1, |(min, _)| min.max(1))),
        Some(corvid_ast::Refinement::LenBetween { min, .. }) if *min >= 1 => format!("{required} minlength=\"{min}\""),
        // A rule of the program's own that refuses empty text, as the
        // compiler found by running it: the browser refuses that text too.
        // Nothing else the rule refuses is checked here.
        Some(rule) if rule.refuses_empty_text() => required.to_string(),
        _ => String::new(),
    };
    // The rule's lengths, and that the text is not blank, are held by the
    // browser too, by the pattern the whole of the text must match
    // ([`corvid_public_json::text_pattern`]). A one-line field carries it as its `pattern`. A
    // box of several lines has no `pattern` in HTML, so it carries it for
    // the page script to check (`form-checks.js`); with no script the
    // server's check, which decides either way, is the one there is.
    let whole_text = rule.and_then(corvid_public_json::text_pattern::text_pattern);
    // An `Int`'s range, for the number control an `Int` is drawn as. A
    // range of decimals is another form of rule and is never read here.
    let number_rule = match rule {
        Some(corvid_ast::Refinement::Between { min, max, .. }) => format!(" min=\"{min}\" max=\"{max}\""),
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
    let value = held.map(|held| format!(" value=\"{}\"", escape(held))).unwrap_or_default();
    // What the form's own check says before anything is sent: the
    // sentence the server's refusal says for the same text.
    let browser_checks_rule = match kind {
        Kind::Text => !text_rule.is_empty() || whole_text.is_some(),
        Kind::Int => !number_rule.is_empty(),
        Kind::Decimal => rule.and_then(corvid_ast::Refinement::decimal_places).is_some(),
        _ => false,
    };
    let said = said_before_sending(&kind, ty, rule, browser_checks_rule, optional, types);
    let marks = format!("{marks}{said}");
    match kind {
        Kind::Text if long => {
            // The line end after the tag is dropped by a browser; without
            // it, text that itself starts with one would lose it.
            let checked_by_script = whole_text.map(|pattern| format!(" {WHOLE_TEXT}=\"{}\"", escape(&pattern))).unwrap_or_default();
            write!(html, "<textarea rows=\"1\" {GROWS}{text_rule}{checked_by_script}{marks} name=\"{name}\">\n{}</textarea>", escape(held.unwrap_or_default())).unwrap()
        }
        Kind::Text => {
            let one_line_pattern = whole_text.map(|pattern| format!(" pattern=\"{}\"", escape(&pattern))).unwrap_or_default();
            write!(html, "<input{text_rule}{one_line_pattern}{marks} name=\"{name}\"{value}>").unwrap()
        }
        Kind::Int => write!(html, "<input{required} type=\"number\" step=\"1\"{number_rule}{marks} name=\"{name}\"{value}>").unwrap(),
        Kind::Float => write!(html, "<input{required} type=\"number\" step=\"any\"{marks} name=\"{name}\"{value}>").unwrap(),
        Kind::Truth => choice(html, &name, &["true".to_string(), "false".to_string()], held, &marks, optional),
        Kind::Choice(options) => choice(html, &name, &options, held, &marks, optional),
        // Exact text. A `Decimal` is not a `type="number"` control, which
        // may rewrite what was typed; the pattern only saves a round trip,
        // and the server reads the text with the `Decimal` parser. A
        // field held to `at_most_places(n)` takes no more digits after
        // the point than that, by the one pattern its schema carries.
        Kind::Decimal => {
            let pattern = decimal_pattern(rule.and_then(corvid_ast::Refinement::decimal_places));
            write!(html, "<input{required} inputmode=\"decimal\" pattern=\"{pattern}\"{marks} name=\"{name}\"{value}>").unwrap()
        }
        // An `Instant` is written with its offset, so the form never
        // guesses a time zone for the person.
        Kind::Instant => write!(html, "<input{required} {INSTANT_CONTROL}{marks} name=\"{name}\"{value}>").unwrap(),
    }
    html.push_str("</label>");
    if let Some(refused) = refused {
        write!(html, "<p id=\"{REFUSED_SENTENCE_ID}{name}\" class=\"corvid-refused\">{}</p>", escape(refused.sentence)).unwrap();
    }
    Ok(())
}

/// The mark on a box of several lines holding the pattern the whole of
/// its text must match ([`corvid_public_json::text_pattern`]), which a one-line field carries
/// as its `pattern`. The page script checks it as a browser checks a
/// `pattern`.
pub const WHOLE_TEXT: &str = "data-corvid-pattern";

/// The mark on a control holding the sentence its field's rule is refused
/// with, when the browser checks that rule too (`min`, `max`, `minlength`,
/// `required` or `pattern` drawn from it, or the pattern the page script
/// checks on a box of several lines).
pub const RULE_SAID: &str = "data-corvid-refused";

/// The mark on a control holding the sentence for text that is not a value
/// of the field's kind at all: a number field holding letters, a blank
/// number, choice or time that must be filled.
pub const UNREADABLE_SAID: &str = "data-corvid-unreadable";

/// The mark on an amount's control whose `pattern` also holds its places:
/// the pattern any amount matches, so the page script can tell an amount
/// with too many places (the rule's sentence) from text that is no amount.
pub const READABLE_PATTERN: &str = "data-corvid-readable";

/// The marks that let a form's own check say what the server would
/// (readiness item 245): each control carries the sentences a refusal of
/// its text says, from the one writer of those words
/// ([`corvid_public_json::refusal_words::Why::message`]), and the page
/// script (`page_forms/form-checks.js`) gives the browser the one that
/// fits why the browser refused, by `setCustomValidity`. The browser's own
/// checks stay, so with no script the form still refuses the same text.
///
/// `held_to` is the field's rule. Its sentence is carried only when
/// `browser_checks_rule`: a rule the browser does not check is never said
/// before sending. A text control has no unreadable text; any other has,
/// and a blank one that must be filled is told what the server tells it.
/// That sentence is the server's for the field under its rule too: an
/// amount it shows is one the rule accepts (`Why::in_a_place_held_to`).
fn said_before_sending(kind: &Kind, ty: &Type, held_to: Option<&corvid_ast::Refinement>, browser_checks_rule: bool, optional: bool, types: &Types<'_>) -> String {
    use corvid_ast::Measured;
    use corvid_public_json::refusal_words::{Kind as Written, Why};
    let rule = held_to.filter(|_| browser_checks_rule);
    let mut said = String::new();
    let measured = if matches!(kind, Kind::Text) { Measured::Characters } else { Measured::Number };
    if let Some(rule) = rule {
        write!(said, " {RULE_SAID}=\"{}\"", escape(&corvid_public_json::why_a_rule_refuses(rule, measured).message())).unwrap();
    }
    // A number's control refuses letters even when it may be left empty; a
    // choice or a time that may be left empty refuses nothing.
    let can_be_unreadable = match kind {
        Kind::Text => false,
        Kind::Int | Kind::Float | Kind::Decimal => true,
        Kind::Truth | Kind::Choice(_) | Kind::Instant => !optional,
    };
    if let Some(written) = Written::of(ty, types).filter(|_| can_be_unreadable) {
        write!(said, " {UNREADABLE_SAID}=\"{}\"", escape(&Why::NotA(written).in_a_place_held_to(held_to).message())).unwrap();
    }
    if let (Kind::Decimal, Some(_)) = (kind, rule) {
        write!(said, " {READABLE_PATTERN}=\"{}\"", escape(&decimal_pattern(None))).unwrap();
    }
    said
}

/// An `Instant` control: text, showing the form the time is written in.
const INSTANT_CONTROL: &str = "placeholder=\"2026-01-31T09:30:00Z\"";

/// A choice among `options`, opened on `chosen`, or on nothing: an empty
/// first option that cannot be chosen, in a control that must be. Text
/// that names no option (a refused value sent back) opens on nothing, so
/// no option is picked on the person's behalf. `marks` are a refused
/// field's attributes. An `optional` choice, an `Option` of one, may be
/// left with nothing chosen: its empty option can be chosen, and it is
/// never `required`.
fn choice(html: &mut String, name: &str, options: &[String], chosen: Option<&str>, marks: &str, optional: bool) {
    let chosen = chosen.filter(|chosen| options.iter().any(|option| option == chosen));
    // A choice drawn holding a value has no empty option, so it cannot be
    // left empty and is not `required`: HTML asks that a `required` select
    // open on an empty option, and here there is none to open on. A tester
    // read the missing `required` on a form drawn again as a loss; the
    // browser can send nothing but one of the options either way.
    match (chosen, optional) {
        (Some(_), false) => write!(html, "<select{marks} name=\"{name}\">").unwrap(),
        (None, false) => write!(html, "<select required{marks} name=\"{name}\"><option value=\"\" selected disabled></option>").unwrap(),
        (Some(_), true) => write!(html, "<select{marks} name=\"{name}\"><option value=\"\"></option>").unwrap(),
        (None, true) => write!(html, "<select{marks} name=\"{name}\"><option value=\"\" selected></option>").unwrap(),
    }
    for (option, shown) in options.iter().zip(shown_options(options)) {
        let selected = if chosen == Some(option.as_str()) { " selected" } else { "" };
        // What is sent is the option's own name, whatever is shown.
        let value = if shown == *option { String::new() } else { format!(" value=\"{}\"", escape(option)) };
        write!(html, "<option{value}{selected}>{}</option>", escape(&shown)).unwrap();
    }
    html.push_str("</select>");
}

/// What a person reads for each of `options`: its name in words, as a
/// field's label is made from its name, so `BusinessCards` is "Business
/// cards". A `Bool`'s `true` and `false` are values and stay as they are.
/// Where two would read the same, each is its own name.
fn shown_options(options: &[String]) -> Vec<String> {
    let shown: Vec<String> = options
        .iter()
        .map(|option| if option.starts_with(char::is_uppercase) { readable_label(option) } else { option.clone() })
        .collect();
    let told_apart = shown.iter().collect::<std::collections::HashSet<_>>().len() == shown.len();
    if told_apart { shown } else { options.to_vec() }
}

/// The fields a page script reads for the record `record` holding
/// `initial`, by path (`settings.volume`): a bounded `Int` as
/// `["integer", value, min, max]`, and any other field as `["field", its
/// description]` ([`described_field`]). A nested record is listed field
/// by field under its own name.
pub fn browser_fields(record: DefId, initial: &J, types: &Types<'_>) -> Result<Vec<(String, Vec<String>)>, String> {
    let mut fields = Vec::new();
    collect_browser_fields(record, initial, types, "", &mut fields)?;
    Ok(fields)
}

fn collect_browser_fields(record: DefId, initial: &J, types: &Types<'_>, prefix: &str, fields: &mut Vec<(String, Vec<String>)>) -> Result<(), String> {
    let invalid = || INVALID_BROWSER_STATE.to_string();
    let record = types.get(&record).ok_or_else(invalid)?;
    let initial = initial.as_object().ok_or_else(invalid)?;
    for field in &record.fields {
        let path = format!("{prefix}{}", field.name);
        let value = initial.get(&field.name).ok_or_else(invalid)?;
        let row = match &field.ty {
            Type::Struct(id) if types.get(id).is_some_and(|declared| declared.variants.is_empty()) => {
                collect_browser_fields(*id, value, types, &format!("{path}."), fields)?;
                continue;
            }
            Type::Int => {
                let Some(corvid_ast::Refinement::Between { min, max, .. }) = field.refinement else {
                    return Err(invalid());
                };
                let n = value.as_i64().ok_or_else(invalid)?;
                vec!["integer".into(), n.to_string(), min.to_string(), max.to_string()]
            }
            _ => vec!["field".into(), described_field(&path, field, value, types)?.to_string()],
        };
        fields.push((path, row));
    }
    Ok(())
}

/// One field as the page script is handed it: its path as `name`, the
/// label its control is drawn with (as a form's is), the JSON schema of
/// what it holds, its `value`, and in `refused` the one sentence that
/// says what to write when a value is refused, the sentence a posted form
/// says for that field
/// (`corvid_public_json::refusal_words::Why::message`).
///
/// A text, a truth or a choice of plain options, or an `Int` or any of
/// those inside an `Option`. An optional field's schema is its inner
/// type's, rule included, that may also be `null`, which is how it holds
/// nothing: a JSON schema's `minLength`, `minimum` and `enum` hold a value
/// only when there is one, as the rule on an `Option` does.
fn described_field(path: &str, field: &corvid_ir::IrField, value: &J, types: &Types<'_>) -> Result<J, String> {
    use corvid_ast::Measured;
    use corvid_public_json::refusal_words::{Kind as Written, Why};
    let invalid = || INVALID_BROWSER_STATE.to_string();
    let optional = matches!(field.ty, Type::Option(_));
    let rule = field.refinement.as_ref();
    let held = !(optional && value.is_null());
    let (mut schema, initial, written, measured) = match field.ty.ruled() {
        Type::String => {
            let mut schema = json!({"type":"string"});
            if let Some((min, max)) = rule.and_then(corvid_ast::Refinement::length_bounds) {
                schema["minLength"] = json!(min);
                schema["maxLength"] = json!(max);
            }
            if rule.is_some_and(corvid_ast::Refinement::refuses_blank) {
                schema["pattern"] = json!(corvid_ast::NOT_BLANK_PATTERN);
            }
            let initial = if held { json!(value.as_str().ok_or_else(invalid)?) } else { J::Null };
            (schema, initial, Written::Text, Measured::Characters)
        }
        // A whole number held by itself is a slider's, listed as an
        // `integer` row; one inside an `Option` may be left empty, which a
        // slider cannot be, so it is described like any other field.
        Type::Int if optional => {
            let (min, max) = rule.and_then(corvid_ast::browser_integer_range).ok_or_else(invalid)?;
            let initial = if held { json!(value.as_i64().ok_or_else(invalid)?) } else { J::Null };
            (json!({"type":"integer","minimum":min,"maximum":max}), initial, Written::WholeNumber, Measured::Number)
        }
        Type::Bool => {
            let initial = if held { json!(value.as_bool().ok_or_else(invalid)?) } else { J::Null };
            (json!({"type":"boolean"}), initial, Written::TrueOrFalse, Measured::Number)
        }
        Type::Struct(id) => {
            let choice = types.get(id).filter(|choice| !choice.variants.is_empty()).ok_or_else(invalid)?;
            let names: Vec<String> = choice.variants.iter().map(|v| v.name.clone()).collect();
            let initial = if held { json!(value.get("variant").and_then(J::as_str).ok_or_else(invalid)?) } else { J::Null };
            (json!({"type":"string","enum":names}), initial, Written::Choice(names), Measured::Number)
        }
        _ => return Err(invalid()),
    };
    if optional {
        let inner = schema["type"].take();
        schema["type"] = json!([inner, "null"]);
        if let Some(options) = schema.get_mut("enum").and_then(J::as_array_mut) {
            options.push(J::Null);
        }
    }
    let refused = match rule {
        Some(rule) => corvid_public_json::why_a_rule_refuses(rule, measured),
        None => Why::NotA(written),
    };
    let label = field.label.clone().unwrap_or_else(|| readable_label(&field.name));
    Ok(json!({"name": path, "label": label, "schema": schema, "value": initial, "refused": refused.message()}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use corvid_ast::{CalcRule, Refinement, Span};

    fn field(name: &str, ty: Type, refinement: Option<Refinement>) -> corvid_ir::IrField {
        corvid_ir::IrField { name: name.into(), ty, refinement, json_key: None, label: None, span: Span::new(0, 0) }
    }

    fn own_rule(words: Option<&str>) -> Refinement {
        Refinement::Calc(CalcRule { name: "is_saturday".into(), span: Span::new(0, 0), message: words.map(str::to_string), def_id: Some(1), refuses_empty_text: true })
    }

    /// A field held to a rule of the program's own is described with the
    /// words the server refuses it with: the author's from `else "..."`,
    /// never "This value is not accepted." where the server says them.
    #[test]
    fn a_live_fields_own_rule_is_described_in_its_authors_words() {
        let types = Types::new();
        let day = field("day", Type::String, Some(own_rule(Some("Write the date as 2027-03-13."))));
        let described = described_field("day", &day, &json!("2027-03-13"), &types).unwrap();
        assert_eq!(described["refused"], "Write the date as 2027-03-13.");
        let plain = field("day", Type::String, Some(own_rule(None)));
        assert_eq!(described_field("day", &plain, &json!("x"), &types).unwrap()["refused"], "This value is not accepted.");
    }

    /// Readiness item 873: a text rule's length reaches the browser, from
    /// the bounds the server checks. A one-line field carries it as its
    /// `pattern`, a box of several lines for the page script, and neither
    /// carries `maxlength`, which counts an emoji as two.
    #[test]
    fn a_text_rules_length_reaches_the_control() {
        let types = Types::new();
        let drawn = |ty: Type, rule: Refinement| {
            let declared = field("it", ty, Some(rule));
            let mut html = String::new();
            control(&mut html, &FormField::from(&declared), None, None, &types).unwrap();
            html
        };
        let length = |min, max| Refinement::LenBetween { min, max, message: None };
        let text = || Type::String;
        assert_eq!(
            drawn(text(), length(2, 20)),
            "<label>It<input required minlength=\"2\" pattern=\"[\\s\\S]{2,20}\" data-corvid-refused=\"Write text of 2 to 20 characters.\" name=\"it\"></label>"
        );
        // Text that may be empty is not `required`, and is still held to
        // its longest length, in the rule's sentence.
        assert_eq!(
            drawn(text(), length(0, 8)),
            "<label>It<input pattern=\"[\\s\\S]{0,8}\" data-corvid-refused=\"Write text of at most 8 characters.\" name=\"it\"></label>"
        );
        // An optional text: checked only when it holds something.
        assert_eq!(
            drawn(Type::Option(Box::new(text())), length(2, 5)),
            "<label>It<input minlength=\"2\" pattern=\"[\\s\\S]{2,5}\" data-corvid-refused=\"Write text of 2 to 5 characters.\" name=\"it\"></label>"
        );
        // Not blank, alone and with a length: one pattern says both.
        assert!(drawn(text(), Refinement::NotBlank { length: None, message: None }).contains(" required minlength=\"1\" pattern=\"[\\s\\S]*\\S[\\s\\S]*\" "));
        assert!(drawn(text(), Refinement::NotBlank { length: Some((1, 30)), message: None }).contains(" required minlength=\"1\" pattern=\"(?=[\\s\\S]{1,30}$)[\\s\\S]*\\S[\\s\\S]*\" "));
        // A box of several lines has no `pattern` in HTML: the script's.
        assert_eq!(
            drawn(text(), length(0, 200)),
            "<label>It<textarea rows=\"1\" data-corvid-grows data-corvid-pattern=\"[\\s\\S]{0,200}\" data-corvid-refused=\"Write text of at most 200 characters.\" name=\"it\">\n</textarea></label>"
        );
        for rule in [length(2, 20), length(0, 200), Refinement::NotBlank { length: Some((1, 2000)), message: None }] {
            let html = drawn(text(), rule);
            assert!(!html.contains("maxlength"), "{html}");
        }
        // The author's words are what the control says.
        let worded = drawn(text(), Refinement::LenBetween { min: 1, max: 8, message: Some("Write a code of up to 8 letters.".into()) });
        assert!(worded.contains(" pattern=\"[\\s\\S]{1,8}\" data-corvid-refused=\"Write a code of up to 8 letters.\""), "{worded}");
        // A rule of the program's own says no length.
        assert_eq!(corvid_public_json::text_pattern::text_pattern(&own_rule(None)), None);
    }

    /// A person reads an option's name in words; what is sent is the name.
    #[test]
    fn an_option_is_shown_in_words_and_sent_by_its_name() {
        let drawn = |options: &[&str], chosen: Option<&str>| {
            let mut html = String::new();
            choice(&mut html, "product", &options.iter().map(|option| option.to_string()).collect::<Vec<_>>(), chosen, "", false);
            html
        };
        assert_eq!(
            drawn(&["BusinessCards", "Flyers"], Some("BusinessCards")),
            r#"<select name="product"><option value="BusinessCards" selected>Business cards</option><option>Flyers</option></select>"#
        );
        assert!(drawn(&["BusinessCards", "Flyers"], None).ends_with(r#"<option value="BusinessCards">Business cards</option><option>Flyers</option></select>"#));
        assert_eq!(drawn(&["true", "false"], Some("true")), r#"<select name="product"><option selected>true</option><option>false</option></select>"#);
        // Two that would read the same are told apart by their names.
        assert_eq!(drawn(&["SetUp", "Set_up"], Some("SetUp")), r#"<select name="product"><option selected>SetUp</option><option>Set_up</option></select>"#);
    }

    /// Each control carries the sentences the server's refusal says for
    /// the text its browser check refuses: the rule's when the browser
    /// checks the rule, and the kind's for text that is no value of it.
    #[test]
    fn a_control_carries_what_the_server_would_say_before_it_is_sent() {
        let types = Types::new();
        let drawn = |declared: &corvid_ir::IrField| {
            let mut html = String::new();
            control(&mut html, &FormField::from(declared), None, None, &types).unwrap();
            html
        };
        let seats = drawn(&field("seats", Type::Int, Some(Refinement::Between { min: 1, max: 99, message: None })));
        assert!(seats.contains(" data-corvid-refused=\"Write a number between 1 and 99.\" data-corvid-unreadable=\"Write a whole number.\""), "{seats}");
        let day = drawn(&field("day", Type::String, Some(own_rule(Some("Write the date as 2027-03-13.")))));
        assert!(day.contains(" required data-corvid-refused=\"Write the date as 2027-03-13.\" name=\"day\""), "{day}");
        assert!(!day.contains(UNREADABLE_SAID), "text is never unreadable: {day}");
        // Text with no rule is refused nothing before sending.
        let any_text = drawn(&field("note", Type::String, None));
        assert!(!any_text.contains("data-corvid-"), "{any_text}");
        let amount = drawn(&field("price", Type::Decimal, Some(Refinement::AtMostPlaces { places: 2, range: None, message: None })));
        assert!(amount.contains(&format!(" data-corvid-refused=\"Write an amount with at most 2 decimal places.\" data-corvid-unreadable=\"Write an amount such as 12.50.\" data-corvid-readable=\"{}\"", escape(&decimal_pattern(None)))), "{amount}");
        // The amount a control shows as an example is one its field's
        // rule accepts, whether or not the browser checks that rule
        // (readiness item 867): one place, a range the usual amount is
        // outside, and no places at all.
        for (rule, such_as) in [
            (Refinement::AtMostPlaces { places: 1, range: None, message: None }, "12.5"),
            (Refinement::Between { min: 100, max: 200, message: None }, "100"),
            (Refinement::AtMostPlaces { places: 0, range: None, message: None }, "12"),
        ] {
            let amount = drawn(&field("price", Type::Decimal, Some(rule)));
            assert!(amount.contains(&format!(" data-corvid-unreadable=\"Write an amount such as {such_as}.\"")), "{amount}");
        }
        // An optional choice may be left empty and refuses nothing.
        let pinned = drawn(&field("pinned", Type::Option(Box::new(Type::Bool)), None));
        assert!(!pinned.contains("data-corvid-"), "{pinned}");
        let flag = drawn(&field("flag", Type::Bool, None));
        assert!(flag.contains(" data-corvid-unreadable=\"Write true or false.\""), "{flag}");
    }
}
