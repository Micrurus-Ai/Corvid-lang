//! Every sentence a refused input says, row by row: what refused the
//! value, what it was told before, and what it is told now. Each row runs
//! the code that refuses the value (the JSON decoder, the reader of
//! request text, the check of a rule) and holds the words it gets.
//!
//! The same rows are the table in
//! `docs/releases/next-what-a-refused-input-says.md`, which the next
//! release's notes list under "what was fixed"
//! (docs/proposals/one-shape-for-a-refused-input.md, slice 3). The file
//! is written from here: run this test with `CORVID_UPDATE_SNAPSHOTS=1`.

use std::collections::HashMap;

use corvid_ast::{CalcRule, Refinement, Span};
use corvid_ir::{IrEnumVariant, IrField, IrType};
use corvid_resolve::DefId;
use corvid_types::text_parameters::{query_field_shape, QueryFieldShape};
use corvid_types::Type;
use serde_json::{json, Value as J};

use super::*;
use crate::action_input_refusals as refusals;
use crate::request_text::{field_texts, request_text_json, FieldTexts};
use crate::{decode_every_refusal, decode_parameter_every_refusal, refinement_violation, UnknownFields, ValueBuilder};

/// Builds nothing: only the refusal is read.
struct Unbuilt;

impl ValueBuilder for Unbuilt {
    type Value = ();
    fn int(&mut self, _: i64) {}
    fn float(&mut self, _: f64) {}
    fn string(&mut self, _: &str) {}
    fn bool(&mut self, _: bool) {}
    fn nothing(&mut self) {}
    fn none(&mut self, _: &Type) {}
    fn some(&mut self, _: &Type, _: ()) {}
    fn list(&mut self, _: &Type, _: Vec<()>) {}
    fn map(&mut self, _: &Type, _: Vec<((), ())>) {}
    fn ok(&mut self, _: &Type, _: ()) {}
    fn err(&mut self, _: &Type, _: ()) {}
    fn record(&mut self, _: &IrType, _: Vec<()>) {}
    fn variant(&mut self, _: &IrType, _: usize, _: Vec<()>) {}
    fn json(&mut self, _: &J) {}
    fn text_scalar(&mut self, _: crate::text_scalar::TextScalar) {}
}

fn span() -> Span {
    Span::new(0, 0)
}

fn field(name: &str, ty: Type, rule: Option<Refinement>) -> IrField {
    IrField { name: name.into(), ty, refinement: rule, label: None, json_key: None, span: span() }
}

const COURSE: Type = Type::Struct(DefId(1));
const PAYMENT: Type = Type::Struct(DefId(2));
const ADDRESS: Type = Type::Struct(DefId(3));
/// The record a row's one value is a field of.
const SENT: DefId = DefId(9);

/// `Course = Starter | Main | Dessert`, `Payment = Card(String) | Cash`,
/// `Address { street: String }`, and `Sent { it: <the row's type> }`.
fn types(it: IrField) -> Vec<IrType> {
    let plain = |name: &str| IrEnumVariant { name: name.into(), fields: vec![], status: None, span: span() };
    vec![
        IrType { id: DefId(1), name: "Course".into(), fields: vec![], variants: vec![plain("Starter"), plain("Main"), plain("Dessert")], span: span() },
        IrType {
            id: DefId(2),
            name: "Payment".into(),
            fields: vec![],
            variants: vec![IrEnumVariant { name: "Card".into(), fields: vec![field("number", Type::String, None)], status: None, span: span() }, plain("Cash")],
            span: span(),
        },
        IrType { id: DefId(3), name: "Address".into(), fields: vec![field("street", Type::String, None)], variants: vec![], span: span() },
        IrType { id: SENT, name: "NewSignUp".into(), fields: vec![it], variants: vec![], span: span() },
    ]
}

/// The refusal of `body`, a JSON body read as the record whose one field
/// `it` has type `ty` and rule `rule`: the first refused value.
fn body(ty: &Type, rule: Option<&Refinement>, body: J) -> Refused {
    let types = types(field("it", ty.clone(), rule.cloned()));
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let refused = decode_every_refusal(&body, &Type::Struct(SENT), &by_id, UnknownFields::Reject, &mut Unbuilt).expect_err("the row's value is refused");
    Refused::from_decoder(Sent::Body, &refused)
}

/// The refusal of `value` sent in a JSON body for a field of type `ty`
/// held to `rule`.
fn in_json(ty: &Type, rule: Option<&Refinement>, value: J) -> Refused {
    body(ty, rule, json!({ "it": value }))
}

/// The refusal of the `texts` a form sent under one name, for a field of
/// type `ty` held to `rule`: read as both servers read request text, by
/// [`field_texts`], [`request_text_json`], the decoder and the rule's
/// check, each of which says why and words nothing.
fn in_a_form(ty: &Type, rule: Option<&Refinement>, texts: &[&str]) -> Refused {
    let it = field("it", ty.clone(), rule.cloned());
    let types = types(it.clone());
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let plain = |ty: &Type| corvid_ir::has_plain_variants(ty, &by_id);
    let shape = query_field_shape(ty, &plain).expect("the row's type can be request text");
    let (QueryFieldShape::One(text) | QueryFieldShape::Optional(text) | QueryFieldShape::Repeated(text)) = shape;
    let given: Vec<String> = texts.iter().map(|text| text.to_string()).collect();
    let first = texts.first().copied();
    let type_name = crate::text_type_name(ty, &by_id);
    let refused_text = |why: Why, raw: Option<&str>| Refused::text_refused(Sent::Form, "it", why, raw, &type_name, None);
    let read = |raw: &str| request_text_json(raw, text);
    let (value, raw) = match field_texts(&given, shape) {
        Err(why) => return refused_text(why, first),
        Ok(FieldTexts::Absent) => (J::Null, None),
        Ok(FieldTexts::One(raw)) => match read(raw) {
            Ok(value) => (value, Some(raw)),
            Err(why) => return refused_text(why.in_a_place_held_to(rule), Some(raw)),
        },
        Ok(FieldTexts::Many(values)) => match values.iter().map(|raw| read(raw)).collect::<Result<Vec<_>, _>>() {
            Ok(values) => (J::Array(values), None),
            Err(why) => return refused_text(why.in_a_place_held_to(rule), first),
        },
    };
    if let Err(refused) = crate::decode(&value, ty, &by_id, UnknownFields::Reject, &mut Unbuilt) {
        return Refused::text_by_rule(Sent::Form, "it", raw, &refused, None);
    }
    let refused = refinement_violation("it", &it, &value).expect("the row's value is refused");
    Refused::text_by_rule(Sent::Form, "it", raw, &refused, None)
}

/// One row: what refused a value, what it was told before this slice (in
/// a JSON body, and in a form, a query or a flag), and what it is told
/// now, by each way of arriving that the row has.
struct Row {
    group: &'static str,
    what: &'static str,
    old_json: &'static str,
    old_text: &'static str,
    /// The refusals the code makes for the row, each way it can arrive.
    refused: Vec<Refused>,
    /// What every one of them says now.
    new: &'static str,
}

const BUILT_IN: &str = "A built-in rule";
const KIND: &str = "A value of the wrong kind";
const NOTHING: &str = "Nothing sent, a key that is no field, a name given twice";
const OWN: &str = "A rule of the program's own";
const NONE: &str = "(cannot be sent so)";
/// A rule added after the sentences were made one: it never said
/// anything else.
const NEW_RULE: &str = "(the rule is new)";

fn rows() -> Vec<Row> {
    let between = Refinement::Between { min: 1, max: 6, message: None };
    let exactly = Refinement::Between { min: 5, max: 5, message: None };
    let decimal = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
    let amount = Refinement::DecimalBetween { min: decimal("0.01"), max: decimal("100000.00"), message: None };
    let places = |places: u8, range: Option<(&str, &str)>| Refinement::AtMostPlaces { places, range: range.map(|(min, max)| corvid_ast::DecimalRange { min: decimal(min), max: decimal(max) }), message: None };
    let named = Refinement::NotBlank { length: Some((1, 40)), message: None };
    let length = |min, max| Refinement::LenBetween { min, max, message: None };
    let not_blank = Refinement::NotBlank { length: None, message: None };
    let strings = Type::List(Box::new(Type::String));
    let both = |ty: &Type, rule: Option<&Refinement>, value: J, text: &str| vec![in_json(ty, rule, value), in_a_form(ty, rule, &[text])];
    let calc = |message: Option<&str>| Refinement::Calc(CalcRule { name: "is_workshop_date".into(), span: span(), message: message.map(Into::into), def_id: None, refuses_empty_text: false });
    let own = |words: Option<&str>| vec![
        Refused::by_own_rule(Sent::Body, "date", "NewSignUp.date", "is_workshop_date", words, "\"tomorrow\""),
        Refused::by_own_rule(Sent::Form, "date", "NewSignUp.date", "is_workshop_date", words, "\"tomorrow\""),
        // A rule nothing here can run still refuses, in the same words.
        in_json(&Type::String, Some(&calc(words)), json!("tomorrow")),
    ];
    let parameter = |given: Option<J>| {
        let types = types(field("it", Type::Int, None));
        let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
        let refused = decode_parameter_every_refusal(given.as_ref(), &Type::Int, Some(&between), &by_id, UnknownFields::Reject, &mut Unbuilt).expect_err("refused");
        refusals::parameter_refusals("seats", &refused).remove(0)
    };
    vec![
        Row {
            group: BUILT_IN,
            what: "`between(1, 6)` on an `Int`, sent `0`",
            old_json: "must be a number between 1 and 6",
            old_text: "`0` is not a number between 1 and 6",
            refused: [both(&Type::Int, Some(&between), json!(0), "0"), vec![parameter(Some(json!(0)))]].concat(),
            new: "Write a number between 1 and 6.",
        },
        Row {
            group: BUILT_IN,
            what: "`between(5, 5)` on an `Int`, sent `4`",
            old_json: "must be the number 5",
            old_text: "`4` is not the number 5",
            refused: both(&Type::Int, Some(&exactly), json!(4), "4"),
            new: "Write the number 5.",
        },
        Row {
            group: BUILT_IN,
            what: "`between(0.01, 100000.00)` on a `Decimal`, sent `0.009`",
            old_json: "must be a number between 0.01 and 100000.00",
            old_text: "`0.009` is not a number between 0.01 and 100000.00",
            refused: both(&Type::Decimal, Some(&amount), json!("0.009"), "0.009"),
            new: "Write a number between 0.01 and 100000.00.",
        },
        Row {
            group: BUILT_IN,
            what: "`at_most_places(2)` on a `Decimal`, sent `1.005` or `1.500`",
            old_json: NEW_RULE,
            old_text: NEW_RULE,
            refused: [both(&Type::Decimal, Some(&places(2, None)), json!("1.005"), "1.005"), both(&Type::Decimal, Some(&places(2, None)), json!("1.500"), "1.500")].concat(),
            new: "Write an amount with at most 2 decimal places.",
        },
        Row {
            group: BUILT_IN,
            what: "`at_most_places(1)` on a `Decimal`, sent `0.25`",
            old_json: NEW_RULE,
            old_text: NEW_RULE,
            refused: both(&Type::Decimal, Some(&places(1, None)), json!("0.25"), "0.25"),
            new: "Write an amount with at most 1 decimal place.",
        },
        Row {
            group: BUILT_IN,
            what: "`at_most_places(0)` on a `Decimal`, sent `7.0`",
            old_json: NEW_RULE,
            old_text: NEW_RULE,
            refused: both(&Type::Decimal, Some(&places(0, None)), json!("7.0"), "7.0"),
            new: "Write an amount with no decimal places.",
        },
        Row {
            group: BUILT_IN,
            what: "`between(0.01, 100000.00) and at_most_places(2)`, sent `1.005` (too many places), `100000.01` (out of range) or `0.001` (both)",
            old_json: NEW_RULE,
            old_text: NEW_RULE,
            refused: ["1.005", "100000.01", "0.001"].into_iter().flat_map(|sent| both(&Type::Decimal, Some(&places(2, Some(("0.01", "100000.00")))), json!(sent), sent)).collect(),
            new: "Write a number between 0.01 and 100000.00 with at most 2 decimal places.",
        },
        Row {
            group: BUILT_IN,
            what: "`len_between(1, 40) and not_blank`, left empty",
            old_json: "must be text of 1 to 40 characters that is not blank",
            old_text: "an empty value is not text of 1 to 40 characters that is not blank",
            refused: both(&Type::String, Some(&named), json!(""), ""),
            new: "Write text of 1 to 40 characters that is not blank.",
        },
        Row {
            group: BUILT_IN,
            what: "`len_between(1, 80)`, left empty",
            old_json: "must be text of 1 to 80 characters",
            old_text: "an empty value is not text of 1 to 80 characters",
            refused: both(&Type::String, Some(&length(1, 80)), json!(""), ""),
            new: "Write text of 1 to 80 characters.",
        },
        Row {
            group: BUILT_IN,
            what: "`len_between(6, 6)`, sent `abc`",
            old_json: "must be text of exactly 6 characters",
            old_text: "`abc` is not text of exactly 6 characters",
            refused: both(&Type::String, Some(&length(6, 6)), json!("abc"), "abc"),
            new: "Write text of exactly 6 characters.",
        },
        Row {
            group: BUILT_IN,
            what: "`len_between(0, 1)`, sent `abc`",
            old_json: "must be text of at most 1 character",
            old_text: "`abc` is not text of at most 1 character",
            refused: both(&Type::String, Some(&length(0, 1)), json!("abc"), "abc"),
            new: "Write text of at most 1 character.",
        },
        Row {
            group: BUILT_IN,
            what: "`not_blank`, sent spaces",
            old_json: "must be text that is not blank",
            old_text: "`   ` is not text that is not blank",
            refused: both(&Type::String, Some(&not_blank), json!("   "), "   "),
            new: "Write text that is not blank.",
        },
        Row {
            group: BUILT_IN,
            what: "`len_between(1, 2)` on a list, sent three items",
            old_json: "must be a list of 1 to 2 items",
            old_text: "a list of 3 items is not a list of 1 to 2 items",
            refused: vec![in_json(&strings, Some(&length(1, 2)), json!(["a", "b", "c"])), in_a_form(&strings, Some(&length(1, 2)), &["a", "b", "c"])],
            new: "Send a list of 1 to 2 items.",
        },
        // A built-in rule with its author's words says them, and nothing
        // else, however the value arrived.
        Row {
            group: BUILT_IN,
            what: "`between(1, 6) else \"Book 1 to 6 seats.\"` on an `Int`, sent `0`",
            old_json: NEW_RULE,
            old_text: NEW_RULE,
            refused: both(&Type::Int, Some(&between.clone().with_message(Some("Book 1 to 6 seats.".into()))), json!(0), "0"),
            new: "Book 1 to 6 seats.",
        },
        Row {
            group: BUILT_IN,
            what: "`len_between(1, 40) and not_blank else \"Give your name.\"`, left empty",
            old_json: NEW_RULE,
            old_text: NEW_RULE,
            refused: both(&Type::String, Some(&named.clone().with_message(Some("Give your name.".into()))), json!(""), ""),
            new: "Give your name.",
        },
        Row {
            group: BUILT_IN,
            what: "`between(0.01, 100000.00) and at_most_places(2) else \"Write an amount to the cent.\"`, sent `1.005`",
            old_json: NEW_RULE,
            old_text: NEW_RULE,
            refused: both(&Type::Decimal, Some(&places(2, Some(("0.01", "100000.00"))).with_message(Some("Write an amount to the cent.".into()))), json!("1.005"), "1.005"),
            new: "Write an amount to the cent.",
        },
        Row {
            group: BUILT_IN,
            what: "`len_between(1, 2) else \"Pick one or two.\"` on a list, sent three items",
            old_json: NEW_RULE,
            old_text: NEW_RULE,
            refused: {
                let rule = length(1, 2).with_message(Some("Pick one or two.".into()));
                vec![in_json(&strings, Some(&rule), json!(["a", "b", "c"])), in_a_form(&strings, Some(&rule), &["a", "b", "c"])]
            },
            new: "Pick one or two.",
        },
        Row {
            group: KIND,
            what: "`Int`, sent `two` or left empty",
            old_json: "must be Int",
            old_text: "`two` is not a whole number; `` is not a whole number",
            refused: [both(&Type::Int, None, json!("two"), "two"), both(&Type::Int, None, json!(7.5), ""), both(&Type::Option(Box::new(Type::Int)), None, json!("two"), "7.5")].concat(),
            new: "Write a whole number.",
        },
        Row {
            group: KIND,
            what: "`Int`, sent `8.0`",
            old_json: "must be Int",
            old_text: "`8.0` is not a whole number",
            refused: both(&Type::Int, None, json!(8.0), "8.0"),
            new: "Write a whole number, with no decimal point.",
        },
        Row {
            group: KIND,
            what: "`Int`, sent a whole number too large to hold",
            old_json: "must be Int",
            old_text: "`9223372036854775808` is not a whole number this program can hold",
            refused: both(&Type::Int, None, json!(9223372036854775808u64), "9223372036854775808"),
            new: "Write a whole number between -9223372036854775808 and 9223372036854775807.",
        },
        Row {
            group: KIND,
            what: "`between(1, 6)` on an `Int`, sent a whole number too large to hold",
            old_json: "must be Int",
            old_text: "`18446744073709551615` is not a whole number this program can hold",
            refused: both(&Type::Int, Some(&between), json!(18446744073709551615u64), "18446744073709551615"),
            new: "Write a number between 1 and 6.",
        },
        Row {
            group: KIND,
            what: "`between(1, 6) else \"Book 1 to 6 seats.\"` on an `Int`, sent a whole number too large to hold",
            old_json: "must be Int",
            old_text: "`18446744073709551615` is not a whole number this program can hold",
            refused: both(&Type::Int, Some(&between.clone().with_message(Some("Book 1 to 6 seats.".into()))), json!(18446744073709551615u64), "18446744073709551615"),
            new: "Book 1 to 6 seats.",
        },
        Row {
            group: KIND,
            what: "`Float`, sent `two`",
            old_json: "must be Float",
            old_text: "`two` is not a number",
            refused: both(&Type::Float, None, json!("two"), "two"),
            new: "Write a number.",
        },
        Row {
            group: KIND,
            what: "`Bool`, sent `yes`",
            old_json: "must be Bool",
            old_text: "`yes` is not `true` or `false`",
            refused: both(&Type::Bool, None, json!("yes"), "yes"),
            new: "Write true or false.",
        },
        Row { group: KIND, what: "`String`, sent a number", old_json: "must be String", old_text: NONE, refused: vec![in_json(&Type::String, None, json!(7))], new: "Write text." },
        Row { group: KIND, what: "`String`, sent text with a NUL character in it", old_json: "(it was taken)", old_text: "(it was taken)", refused: both(&Type::String, None, json!("ab\0cd"), "ab\0cd"), new: "Write text without a NUL character (the character with the number 0)." },
        Row {
            group: KIND,
            what: "`Decimal`, sent `12,50` or left empty",
            old_json: "must be Decimal",
            old_text: "`12,50` is not Decimal; `` is not Decimal",
            refused: [both(&Type::Decimal, None, json!("12,50"), "12,50"), both(&Type::Decimal, None, json!(true), "")].concat(),
            new: "Write an amount such as 12.50.",
        },
        Row {
            group: KIND,
            what: "`Decimal`, sent a JSON number",
            old_json: "must be Decimal",
            old_text: NONE,
            refused: vec![in_json(&Type::Decimal, None, json!(12.5))],
            new: "Write an amount as text, such as \"12.50\".",
        },
        Row {
            group: KIND,
            what: "`Duration`, sent `an hour`",
            old_json: "must be Duration",
            old_text: "`an hour` is not Duration",
            refused: both(&Type::Duration, None, json!("an hour"), "an hour"),
            new: "Write a length of time such as PT1H30M.",
        },
        Row {
            group: KIND,
            what: "`Instant`, sent `tomorrow`",
            old_json: "must be Instant",
            old_text: "`tomorrow` is not Instant",
            refused: both(&Type::Instant, None, json!("tomorrow"), "tomorrow"),
            new: "Write a date and time such as 2026-07-11T08:30:00Z.",
        },
        Row {
            group: KIND,
            what: "`TimeZone`, sent `here`",
            old_json: "must be TimeZone",
            old_text: "`here` is not TimeZone",
            refused: both(&Type::TimeZone, None, json!("here"), "here"),
            new: "Write a time zone such as Europe/Berlin.",
        },
        Row {
            group: KIND,
            what: "`ZonedTime`, sent `tomorrow`",
            old_json: "must be ZonedTime",
            old_text: "`tomorrow` is not ZonedTime",
            refused: both(&Type::ZonedTime, None, json!("tomorrow"), "tomorrow"),
            new: "Write a date and time with its time zone, such as 2026-03-29T03:30:00+02:00[Europe/Berlin].",
        },
        Row {
            group: KIND,
            what: "`Currency`, sent `euro`",
            old_json: "must be Currency",
            old_text: "`euro` is not Currency",
            refused: both(&Type::Currency, None, json!("euro"), "euro"),
            new: "Write a currency code such as EUR.",
        },
        Row {
            group: KIND,
            what: "`Locale`, sent `?`",
            old_json: "must be Locale",
            old_text: "`?` is not Locale",
            refused: both(&Type::Locale, None, json!("?"), "?"),
            new: "Write a language tag such as de-DE.",
        },
        Row {
            group: KIND,
            what: "`Bytes`, sent `?`",
            old_json: "must be Bytes",
            old_text: "`?` is not Bytes",
            refused: both(&Type::Bytes, None, json!("?"), "?"),
            new: "Write bytes as base64url text.",
        },
        Row {
            group: KIND,
            what: "a choice with no data (`Starter`, `Main`, `Dessert`), sent `Soup`",
            old_json: "must be one of Starter, Main, Dessert; must be Course",
            old_text: "`Soup` is not one of Starter, Main, Dessert",
            refused: [both(&COURSE, None, json!("Soup"), "Soup"), vec![in_json(&COURSE, None, json!(7)), in_json(&COURSE, None, json!({ "variant": "Soup" }))]].concat(),
            new: "Choose one of Starter, Main, Dessert.",
        },
        Row {
            group: KIND,
            what: "a choice with data (`Card`, `Cash`), sent its name alone",
            old_json: "must be Payment",
            old_text: NONE,
            refused: vec![in_json(&PAYMENT, None, json!("Card"))],
            new: "Send an object whose variant is one of Card, Cash.",
        },
        Row {
            group: KIND,
            what: "a choice with data, sent an object whose `variant` it does not have",
            old_json: "must be one of Card, Cash",
            old_text: NONE,
            refused: vec![in_json(&PAYMENT, None, json!({ "variant": "Cheque" }))],
            new: "Choose one of Card, Cash.",
        },
        Row { group: KIND, what: "a list, sent text", old_json: "must be List<String>", old_text: NONE, refused: vec![in_json(&strings, None, json!("a"))], new: "Send a list." },
        Row {
            group: KIND,
            what: "a record, sent text (a field, or the whole body)",
            old_json: "must be Address; must be NewSignUp",
            old_text: NONE,
            refused: vec![in_json(&ADDRESS, None, json!("here")), body(&Type::Int, None, json!("here")), in_json(&Type::Map(Box::new(Type::String), Box::new(Type::Int)), None, json!("here"))],
            new: "Send an object.",
        },
        Row {
            group: KIND,
            what: "a map whose keys are not text, sent text",
            old_json: "must be Map<Int, String>",
            old_text: NONE,
            refused: vec![in_json(&Type::Map(Box::new(Type::Int), Box::new(Type::String)), None, json!("here"))],
            new: "Send a list of pairs, each a key and its value.",
        },
        Row {
            group: KIND,
            what: "a `Result`, sent text",
            old_json: "must be Result<Int, String>",
            old_text: NONE,
            refused: vec![in_json(&Type::Result(Box::new(Type::Int), Box::new(Type::String)), None, json!("here"))],
            new: "Send an object with ok or err.",
        },
        Row { group: KIND, what: "`Nothing`, sent text", old_json: "must be null", old_text: NONE, refused: vec![in_json(&Type::Nothing, None, json!("here"))], new: "Send null." },
        Row {
            group: KIND,
            what: "a `Secret`, which has no JSON form",
            old_json: "must be a type with a JSON form (`Secret` has none)",
            old_text: NONE,
            refused: vec![in_json(&Type::Secret, None, json!("hunter2"))],
            new: "This value is not accepted.",
        },
        Row {
            group: NOTHING,
            what: "nothing sent for a required field or parameter",
            old_json: "is required",
            old_text: "is required (on the form: `Fill this in.`; on a failure page: `Seats is needed.`)",
            refused: vec![body(&Type::Int, None, json!({})), in_a_form(&Type::Int, None, &[]), parameter(None)],
            new: "Fill this in.",
        },
        Row {
            group: NOTHING,
            what: "a key the type does not declare",
            old_json: "must be no field (`NewSignUp` declares no `seat`)",
            old_text: NONE,
            refused: vec![body(&Type::Option(Box::new(Type::Int)), None, json!({ "seat": 1 }))],
            new: "This is not a field of what is expected here.",
        },
        Row {
            group: NOTHING,
            what: "a name that holds one value, given twice in a form, a query or flags",
            old_json: NONE,
            old_text: "form param `tag` is given 2 times, but holds one value",
            refused: vec![in_a_form(&Type::String, None, &["a", "b"]), in_a_form(&Type::Option(Box::new(Type::Int)), None, &["1", "2"])],
            new: "Give one value here.",
        },
        Row {
            group: OWN,
            what: "`where is_workshop_date else \"Write the date as 2027-03-13.\"`",
            old_json: "Write the date as 2027-03-13.",
            old_text: "Write the date as 2027-03-13.",
            refused: own(Some("Write the date as 2027-03-13.")),
            new: "Write the date as 2027-03-13.",
        },
        Row {
            group: OWN,
            what: "`where is_workshop_date`, with no `else`",
            old_json: "must satisfy `is_workshop_date`",
            old_text: "must satisfy `is_workshop_date`",
            refused: own(None),
            new: "This value is not accepted.",
        },
    ]
}

/// One `detail`, or one line of `corvid act`: what was said before, and
/// what the code says now.
struct Line {
    what: &'static str,
    old: &'static str,
    now: String,
    new: &'static str,
}

fn details() -> Vec<Line> {
    let between = Refinement::Between { min: 1, max: 6, message: None };
    let seats = |sent| {
        let mut refused = in_a_form(&Type::Int, Some(&between), &["0"]);
        refused.path = "seats".into();
        refused.sent = sent;
        refused
    };
    let seats_json = || {
        let mut refused = in_json(&Type::Int, Some(&between), json!(0));
        refused.path = "seats".into();
        refused
    };
    let date = |words: Option<&str>| Refused::by_own_rule(Sent::Body, "date", "NewSignUp.date", "is_workshop_date", words, "\"tomorrow\"");
    let detail = |refused: Vec<Refused>| RefusedInput::new("invalid_input", refused).unwrap().detail();
    let pairs = Refused::by_decoder(Sent::ActionParameter, "pairs", "Int", "a string", None).because(Why::NotA(Kind::WholeNumber)).under("order");
    let twice = {
        let mut refused = in_a_form(&Type::String, None, &["a", "b"]);
        refused.path = "tag".into();
        refused.sent = Sent::Query;
        refused
    };
    vec![
        Line { what: "a JSON body, a built-in rule first", old: "at `seats`: expected a number between 1 and 6, found 0", now: detail(vec![seats_json()]), new: "`seats`: Write a number between 1 and 6." },
        Line {
            what: "a JSON value inside one of an action's several parameters",
            old: "parameter `order`: at `pairs`: expected Int, found a string",
            now: detail(vec![pairs]),
            new: "`order.pairs`: Write a whole number.",
        },
        Line {
            what: "a form's field with no `shown as`",
            old: "form param `seats`: `0` is not a number between 1 and 6",
            now: detail(vec![seats(Sent::Form)]),
            new: "`seats`: Write a number between 1 and 6.",
        },
        Line {
            what: "a form's field with `shown as \"Seats\"`",
            old: "Seats must be a number between 1 and 6.",
            now: detail(vec![seats(Sent::Form).shown_as(Some("Seats"))]),
            new: "`seats`: Write a number between 1 and 6.",
        },
        Line {
            what: "a query's field",
            old: "query param `seats`: `0` is not a number between 1 and 6",
            now: detail(vec![seats(Sent::Query)]),
            new: "`seats`: Write a number between 1 and 6.",
        },
        Line { what: "a query's or a form's field that was not sent", old: "missing query param `seats`", now: detail(vec![Refused::missing_text(Sent::Query, "seats", "Int")]), new: "`seats`: Fill this in." },
        Line { what: "a name given twice", old: "query param `tag` is given 2 times, but holds one value", now: detail(vec![twice]), new: "`tag`: Give one value here." },
        Line {
            what: "a rule of the program's own, with `else`",
            old: "`NewSignUp.date`: Write the date as 2027-03-13. (this value is \"tomorrow\", which `is_workshop_date` refuses)",
            now: detail(vec![date(Some("Write the date as 2027-03-13."))]),
            new: "`date`: Write the date as 2027-03-13.",
        },
        Line {
            what: "a rule of the program's own, with no `else`",
            old: "`NewSignUp.date` must satisfy `is_workshop_date`, and this value does not: \"tomorrow\"",
            now: detail(vec![date(None)]),
            new: "`date`: This value is not accepted.",
        },
        Line {
            what: "two values refused",
            old: "(the first value's sentence alone)",
            now: detail(vec![date(Some("Write the date as 2027-03-13.")), seats_json()]),
            new: "`date`: Write the date as 2027-03-13. (1 more value was refused.)",
        },
        Line {
            what: "three values refused",
            old: "(the first value's sentence alone)",
            now: detail(vec![seats_json(), date(None), Refused::missing_text(Sent::Body, "name", "String")]),
            new: "`seats`: Write a number between 1 and 6. (2 more values were refused.)",
        },
        Line { what: "a whole body that is not an object", old: "expected NewSignUp, found a string", now: detail(vec![body(&Type::Int, None, json!("here"))]), new: "Send an object." },
        Line {
            what: "an action's input that is not an object",
            old: "the input is a JSON object with one field per parameter",
            now: refusals::input_not_an_object().detail(),
            new: "Send an object.",
        },
        Line {
            what: "an action's input with a key that is no parameter",
            old: "`seat` is not a parameter of `sign_up`",
            now: refusals::no_such_parameter("sign_up", "seat").detail(),
            new: "`seat`: This is not a field of what is expected here.",
        },
        Line {
            what: "a path value (`/orders/{id}`, asked `/orders/x`)",
            old: "id: `x` is not a whole number",
            now: one_line_because("id", &request_text_json("x", corvid_types::text_parameters::TextShape::Int).unwrap_err()),
            new: "`id`: Write a whole number.",
        },
    ]
}

/// Every row says the new words, each way the value can arrive.
#[test]
fn every_refusal_says_its_one_sentence_however_it_arrived() {
    for row in rows() {
        assert!(!row.refused.is_empty(), "{}", row.what);
        for refused in &row.refused {
            assert_eq!(refused.message(), row.new, "{}: {refused:?}", row.what);
            assert_eq!(refused.entry()["message"], row.new, "{}", row.what);
        }
    }
}

/// Every `detail` is the first entry's line and the count of the rest.
#[test]
fn every_detail_is_made_from_the_list() {
    for line in details() {
        assert_eq!(line.now, line.new, "{}", line.what);
    }
}

/// No sentence names the field, shows the value, marks code or names a
/// type or a calc: it stands on its own under a field.
#[test]
fn no_sentence_names_a_field_a_value_a_type_or_a_calc() {
    for row in rows() {
        for name in ["`", "NewSignUp", "is_workshop_date", "Int", "Decimal", "String", "Bool", "Float", "Course", "Payment", "Address", "List<", "Map<"] {
            assert!(!row.new.contains(name), "{}: `{}` holds `{name}`", row.what, row.new);
        }
        assert!(row.new.starts_with(char::is_uppercase) && row.new.ends_with('.'), "{}: {}", row.what, row.new);
    }
}

const BEGIN: &str = "<!-- written by the test `the_release_notes_list_every_sentence`: begin -->";
const END: &str = "<!-- written by the test: end -->";

/// A cell of a Markdown table: a bar inside it does not end it.
fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

/// Words a person reads, in code marks, however many of those they hold.
fn quoted(words: &str) -> String {
    if words.starts_with('(') {
        return words.to_string();
    }
    if words.contains('`') {
        format!("`` {words} ``")
    } else {
        format!("`{words}`")
    }
}

/// The tables the release notes copy, written from the rows above.
fn tables() -> String {
    let mut out = String::new();
    let mut group = "";
    for row in rows() {
        if row.group != group {
            group = row.group;
            out.push_str(&format!("\n### {group}\n\n| Refused | `message` before, in a JSON body | `message` before, in a form, a query or a flag | `message` now, everywhere |\n| --- | --- | --- | --- |\n"));
        }
        out.push_str(&format!("| {} | {} | {} | {} |\n", cell(row.what), cell(&quoted(row.old_json)), cell(&quoted(row.old_text)), cell(&quoted(&row.refused[0].message()))));
    }
    out.push_str("\n### `detail`\n\n| Refused | `detail` before | `detail` now |\n| --- | --- | --- |\n");
    for line in details() {
        out.push_str(&format!("| {} | {} | {} |\n", cell(line.what), cell(&quoted(line.old)), cell(&quoted(&line.now))));
    }
    out
}

/// `docs/releases/next-what-a-refused-input-says.md` lists every
/// sentence, old beside new, as these rows say them.
#[test]
fn the_release_notes_list_every_sentence() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/releases/next-what-a-refused-input-says.md");
    let page = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display())).replace("\r\n", "\n");
    let (before, rest) = page.split_once(BEGIN).expect("the page marks where its tables begin");
    let (written, after) = rest.split_once(END).expect("the page marks where its tables end");
    let tables = format!("\n{}\n", tables());
    if written == tables {
        return;
    }
    if std::env::var("CORVID_UPDATE_SNAPSHOTS").is_ok() {
        std::fs::write(&path, format!("{before}{BEGIN}{tables}{END}{after}")).unwrap();
        return;
    }
    panic!("docs/releases/next-what-a-refused-input-says.md is out of date; rerun this test with CORVID_UPDATE_SNAPSHOTS=1\n{tables}");
}

/// A form's text is told what refused it and what was expected in the
/// words a JSON body's value is, row by row (readiness 881): every form
/// refusal's `rule`, and its `expected` beside the list, are ones a JSON
/// refusal of the same row says. What was found is the text as it was
/// sent, or what a JSON body's missing field is found as. A rule of the
/// program's own has no `expected`, in a form as in JSON.
#[test]
fn a_forms_text_is_told_what_a_json_bodys_value_is_told_was_expected() {
    for row in rows() {
        let (in_a_form, in_json): (Vec<&Refused>, Vec<&Refused>) = row.refused.iter().partition(|refused| refused.sent == Sent::Form);
        let rules: Vec<&str> = in_json.iter().map(|refused| refused.rule()).collect();
        let expected: Vec<String> = in_json.iter().filter_map(|refused| refused.expected_and_found()).map(|(expected, _)| expected).collect();
        for refused in in_a_form {
            if let RefusedBy::OwnRule { .. } = refused.by {
                assert_eq!(refused.expected_and_found(), None, "{}", row.what);
                continue;
            }
            let (said, found) = refused.expected_and_found().unwrap_or_else(|| panic!("{}: no `expected` for {refused:?}", row.what));
            // The body beside the list carries the pair.
            let body = RefusedInput::new("invalid_form", vec![refused.clone()]).unwrap().to_json();
            assert_eq!((body["expected"].as_str(), body["found"].as_str()), (Some(said.as_str()), Some(found.as_str())), "{}: {body}", row.what);
            if refused.missing() {
                assert_eq!(found, crate::FIELD_MISSING, "{}", row.what);
            } else {
                assert_eq!(found, refused.found(), "{}: found is what the entry says was found", row.what);
            }
            // A row only a form can send (a name given twice) names the type.
            if in_json.is_empty() {
                assert_eq!(said, refused.rule(), "{}", row.what);
                continue;
            }
            assert!(rules.contains(&refused.rule()), "{}: a form's `rule` is `{}`, and JSON's {rules:?}", row.what, refused.rule());
            assert!(expected.contains(&said), "{}: a form's `expected` is `{said}`, and JSON's {expected:?}", row.what);
        }
    }
}
