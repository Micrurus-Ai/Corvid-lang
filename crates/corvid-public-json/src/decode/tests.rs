//! The decoder's ownership contract: on success every built value is
//! consumed into the root, and on failure every built value is handed
//! back through `discard`. The native runtime counts references, so a
//! value that is neither consumed nor discarded is a leak there.
//! The mapping's accepted shapes and messages are tested through the
//! interpreter in `corvid-vm`'s `public_json` tests.

use super::*;
use corvid_ast::{Refinement, Span};
use corvid_ir::{IrEnumVariant, IrField};
use serde_json::json;
use std::collections::HashSet;

/// Values are tokens; `live` holds every token built and not yet
/// consumed by a parent or discarded.
#[derive(Default)]
pub(super) struct Counting {
    next: u32,
    live: HashSet<u32>,
}

impl Counting {
    fn make(&mut self) -> u32 {
        self.next += 1;
        self.live.insert(self.next);
        self.next
    }
    fn consume(&mut self, token: u32) {
        assert!(self.live.remove(&token), "token {token} consumed twice or never built");
    }
}

impl ValueBuilder for Counting {
    type Value = u32;
    fn int(&mut self, _: i64) -> u32 { self.make() }
    fn float(&mut self, _: f64) -> u32 { self.make() }
    fn string(&mut self, _: &str) -> u32 { self.make() }
    fn bool(&mut self, _: bool) -> u32 { self.make() }
    fn nothing(&mut self) -> u32 { self.make() }
    fn none(&mut self, _: &Type) -> u32 { self.make() }
    fn some(&mut self, _: &Type, value: u32) -> u32 { self.consume(value); self.make() }
    fn list(&mut self, _: &Type, items: Vec<u32>) -> u32 {
        items.into_iter().for_each(|item| self.consume(item));
        self.make()
    }
    fn map(&mut self, _: &Type, entries: Vec<(u32, u32)>) -> u32 {
        for (key, value) in entries {
            self.consume(key);
            self.consume(value);
        }
        self.make()
    }
    fn ok(&mut self, _: &Type, value: u32) -> u32 { self.consume(value); self.make() }
    fn err(&mut self, _: &Type, value: u32) -> u32 { self.consume(value); self.make() }
    fn record(&mut self, record: &IrType, fields: Vec<u32>) -> u32 {
        assert_eq!(fields.len(), record.fields.len(), "a record gets every declared field");
        fields.into_iter().for_each(|field| self.consume(field));
        self.make()
    }
    fn variant(&mut self, sum: &IrType, index: usize, fields: Vec<u32>) -> u32 {
        assert_eq!(fields.len(), sum.variants[index].fields.len());
        fields.into_iter().for_each(|field| self.consume(field));
        self.make()
    }
    fn json(&mut self, _: &J) -> u32 { self.make() }
    fn text_scalar(&mut self, _: crate::text_scalar::TextScalar) -> u32 { self.make() }
    fn discard(&mut self, value: u32) { self.consume(value); }
}

fn field(name: &str, ty: Type) -> IrField {
    IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span: Span::new(0, 0) }
}

/// `Line { sku: String, quantity: Int where between(1, 99) }`,
/// `Order { id: Int, lines: List<Line>, tags: Map<String, Int>, note: Option<String> }`,
/// `Outcome = Saved(Int) | Changed(Int, String)`.
fn types() -> Vec<IrType> {
    let mut quantity = field("quantity", Type::Int);
    quantity.refinement = Some(Refinement::Between { min: 1, max: 99, message: None });
    let span = Span::new(0, 0);
    vec![
        IrType { id: DefId(1), name: "Line".into(), fields: vec![field("sku", Type::String), quantity], variants: vec![], span },
        IrType {
            id: DefId(2),
            name: "Order".into(),
            fields: vec![
                field("id", Type::Int),
                field("lines", Type::List(Box::new(Type::Struct(DefId(1))))),
                field("tags", Type::Map(Box::new(Type::String), Box::new(Type::Int))),
                field("note", Type::Option(Box::new(Type::String))),
            ],
            variants: vec![],
            span,
        },
        IrType {
            id: DefId(3),
            name: "Outcome".into(),
            fields: vec![],
            variants: vec![
                IrEnumVariant { name: "Saved".into(), fields: vec![field("shelf", Type::Int)], status: None, span },
                IrEnumVariant { name: "Changed".into(), fields: vec![field("shelf", Type::Int), field("title", Type::String)], status: None, span },
            ],
            span,
        },
    ]
}

fn run(json: J, ty: &Type) -> (Result<u32, JsonDecodeError>, Counting) {
    let types = types();
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let mut builder = Counting::default();
    let result = decode(&json, ty, &by_id, UnknownFields::Reject, &mut builder);
    (result, builder)
}

const ORDER: Type = Type::Struct(DefId(2));

#[test]
fn a_successful_decode_leaves_only_the_root_alive() {
    let (result, builder) = run(
        json!({"id": 7, "lines": [{"sku": "a", "quantity": 2}], "tags": {"x": 1}, "note": null}),
        &ORDER,
    );
    let root = result.expect("decodes");
    assert_eq!(builder.live, HashSet::from([root]));
}

#[test]
fn every_failure_releases_what_was_built_before_it() {
    let failures = [
        // A refinement failure after the field itself decoded.
        json!({"id": 7, "lines": [{"sku": "a", "quantity": 2}, {"sku": "b", "quantity": 100}], "tags": {}}),
        // A wrong kind deep in a list, after earlier elements built.
        json!({"id": 7, "lines": [{"sku": "a", "quantity": 2}, {"sku": 5, "quantity": 2}], "tags": {}}),
        // A map value failing after other entries built.
        json!({"id": 7, "lines": [], "tags": {"a": 1, "b": "two"}}),
        // A missing required field after earlier fields built.
        json!({"id": 7, "lines": [{"sku": "a", "quantity": 2}]}),
    ];
    for json in failures {
        let (result, builder) = run(json.clone(), &ORDER);
        assert!(result.is_err(), "{json} must fail");
        assert!(builder.live.is_empty(), "{json} leaked {:?}", builder.live);
    }
}

#[test]
fn an_absent_tainted_option_field_is_none() {
    let span = Span::new(0, 0);
    let note = IrType {
        id: DefId(9),
        name: "Note".into(),
        fields: vec![field("origin", Type::Tainted(Box::new(Type::Option(Box::new(Type::Int)))))],
        variants: vec![],
        span,
    };
    let by_id: HashMap<DefId, &IrType> = [(note.id, &note)].into_iter().collect();
    let mut builder = Counting::default();
    let decoded = decode(&json!({}), &Type::Struct(DefId(9)), &by_id, UnknownFields::Reject, &mut builder);
    assert!(decoded.is_ok(), "{decoded:?}");
}

#[test]
fn failures_inside_results_pairs_and_variants_release_too() {
    let outcome = Type::Struct(DefId(3));
    let result_ty = Type::Result(Box::new(Type::List(Box::new(Type::Int))), Box::new(Type::String));
    let pairs = Type::Map(Box::new(Type::Int), Box::new(Type::String));
    let cases = [
        (json!({"ok": [1, 2, "three"]}), result_ty),
        (json!([[1, "a"], [2, 3]]), pairs.clone()),
        (json!([[1, "a"], ["two", "b"]]), pairs),
        (json!({"variant": "Changed", "fields": [3, 4]}), outcome),
    ];
    for (json, ty) in cases {
        let (result, builder) = run(json.clone(), &ty);
        assert!(result.is_err(), "{json} must fail");
        assert!(builder.live.is_empty(), "{json} leaked {:?}", builder.live);
    }
}

#[test]
fn a_list_fields_length_refinement_is_checked() {
    let mut picks = field("picks", Type::List(Box::new(Type::String)));
    picks.refinement = Some(Refinement::LenBetween { min: 1, max: 2, message: None });
    let span = Span::new(0, 0);
    let types = vec![IrType { id: DefId(9), name: "Pick".into(), fields: vec![picks], variants: vec![], span }];
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let decode_picks = |json: J| {
        let mut builder = Counting::default();
        let result = decode(&json, &Type::Struct(DefId(9)), &by_id, UnknownFields::Reject, &mut builder);
        (result, builder)
    };
    for (json, length) in [(json!({"picks": []}), 0), (json!({"picks": ["a", "b", "c"]}), 3)] {
        let (result, builder) = decode_picks(json.clone());
        let error = result.expect_err("a list outside its length refinement is refused");
        assert_eq!(error.path, "picks");
        assert_eq!(error.expected, "a list of 1 to 2 items");
        assert_eq!(error.found, format!("a list of {length} items"));
        assert!(builder.live.is_empty(), "{json} leaked {:?}", builder.live);
    }
    let (result, _) = decode_picks(json!({"picks": ["a"]}));
    assert!(result.is_ok(), "a list within its refinement decodes");
}

/// A `Decimal` arrives as text and is held to its range by its digits:
/// each bound passes, one step past each is refused in words, with the
/// rule as written and the value that was sent.
#[test]
fn a_decimal_fields_range_is_checked_exactly() {
    let decimal = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
    let mut amount = field("amount", Type::Decimal);
    amount.refinement = Some(Refinement::DecimalBetween { min: decimal("0.01"), max: decimal("100000"), message: None });
    for inside in ["0.01", "0.010", "19.90", "100000", "100000.00"] {
        assert!(super::refinement_violation("amount", &amount, &json!(inside)).is_none(), "{inside} is inside the range");
    }
    for outside in ["0.009", "0", "-5", "100000.01"] {
        let refused = super::refinement_violation("amount", &amount, &json!(outside)).unwrap_or_else(|| panic!("{outside} was decoded unchecked"));
        assert_eq!(refused.expected, "a number between 0.01 and 100000");
        assert_eq!(refused.found, format!("\"{outside}\""));
        assert_eq!(refused.rule.as_deref(), Some("between(0.01, 100000)"));
        assert_eq!(refused.value, Some(json!(outside)));
    }
    // Under `Tainted`, as an `Int`'s range is.
    let mut tainted = amount.clone();
    tainted.ty = Type::Tainted(Box::new(Type::Decimal));
    assert!(super::refinement_violation("amount", &tainted, &json!("0.009")).is_some());
    // A range held with whole bounds is the same range: never passed over.
    let mut whole = field("amount", Type::Decimal);
    whole.refinement = Some(Refinement::Between { min: 1, max: 5, message: None });
    assert!(super::refinement_violation("amount", &whole, &json!("5.01")).is_some());
    assert!(super::refinement_violation("amount", &whole, &json!("5.00")).is_none());
}

/// A `Decimal` held to a number of places is refused text written with
/// more, counted as written: `1.500` has three. Joined to a range, a
/// value that breaks either, or both, is refused with the one sentence
/// that says both, the rule as written and the value that was sent.
#[test]
fn a_decimal_fields_places_are_counted_as_written() {
    let decimal = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
    let mut amount = field("amount", Type::Decimal);
    amount.refinement = Some(Refinement::AtMostPlaces { places: 2, range: None, message: None });
    for inside in ["12.5", "1.50", "0", "-3.25", "+7"] {
        assert!(super::refinement_violation("amount", &amount, &json!(inside)).is_none(), "{inside} has at most two places");
    }
    for outside in ["1.005", "1.500", "0.000"] {
        let refused = super::refinement_violation("amount", &amount, &json!(outside)).unwrap_or_else(|| panic!("{outside} was decoded unchecked"));
        assert_eq!(refused.expected, "an amount with at most 2 decimal places");
        assert_eq!(refused.found, format!("\"{outside}\""));
        assert_eq!(refused.rule.as_deref(), Some("at_most_places(2)"));
        assert_eq!(refused.value, Some(json!(outside)));
        assert_eq!(refused.why.message(), "Write an amount with at most 2 decimal places.");
    }
    let mut whole = field("count", Type::Decimal);
    whole.refinement = Some(Refinement::AtMostPlaces { places: 0, range: None, message: None });
    assert!(super::refinement_violation("count", &whole, &json!("7")).is_none());
    let refused = super::refinement_violation("count", &whole, &json!("7.0")).expect("a point is a place");
    assert_eq!(refused.why.message(), "Write an amount with no decimal places.");

    let mut priced = field("amount", Type::Tainted(Box::new(Type::Decimal)));
    priced.refinement = Some(Refinement::AtMostPlaces { places: 2, range: Some(corvid_ast::DecimalRange { min: decimal("0.01"), max: decimal("100000") }), message: None });
    for inside in ["0.01", "19.9", "100000.00"] {
        assert!(super::refinement_violation("amount", &priced, &json!(inside)).is_none(), "{inside}");
    }
    // In range with too many places, the right places out of range, both.
    for outside in ["1.005", "100000.01", "0.001"] {
        let refused = super::refinement_violation("amount", &priced, &json!(outside)).unwrap_or_else(|| panic!("{outside} was decoded unchecked"));
        assert_eq!(refused.expected, "a number between 0.01 and 100000 with at most 2 decimal places", "{outside}");
        assert_eq!(refused.rule.as_deref(), Some("between(0.01, 100000) and at_most_places(2)"), "{outside}");
        assert_eq!(refused.why.message(), "Write a number between 0.01 and 100000 with at most 2 decimal places.", "{outside}");
        assert_eq!(refused.value, Some(json!(outside)));
    }
}

/// One of an action's own parameters is read holding its rule: a value
/// that reads as its type and breaks the rule is refused with the
/// expected words, the rule as written and the value a record's field of
/// that type and rule is refused with, and what was built for it is
/// handed back. Without a rule the same value is read.
#[test]
fn a_parameter_is_read_holding_its_rule_as_a_records_field_is() {
    let decimal = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
    let by_id: HashMap<DefId, &IrType> = HashMap::new();
    let read = |given: Option<J>, ty: &Type, rule: Option<&Refinement>| {
        let mut builder = Counting::default();
        let result = decode_parameter_every_refusal(given.as_ref(), ty, rule, &by_id, UnknownFields::Reject, &mut builder);
        (result, builder)
    };
    let list = Type::List(Box::new(Type::String));
    for (ty, rule, outside, inside) in [
        (Type::Int, Refinement::Between { min: 1, max: 9, message: None }, json!(30), json!(9)),
        (Type::String, Refinement::LenBetween { min: 2, max: 8, message: None }, json!("x"), json!("xy")),
        (Type::String, Refinement::NotBlank { length: None, message: None }, json!("  "), json!("a")),
        (Type::Decimal, Refinement::DecimalBetween { min: decimal("0.50"), max: decimal("20.00"), message: None }, json!("20.01"), json!("20.00")),
        (Type::Decimal, Refinement::AtMostPlaces { places: 2, range: None, message: None }, json!("1.500"), json!("1.50")),
        (
            Type::Decimal,
            Refinement::AtMostPlaces { places: 2, range: Some(corvid_ast::DecimalRange { min: decimal("0.50"), max: decimal("20.00") }), message: None },
            json!("1.005"),
            json!("20"),
        ),
        (list, Refinement::LenBetween { min: 1, max: 2, message: None }, json!(["a", "b", "c"]), json!(["a"])),
    ] {
        let (result, builder) = read(Some(outside.clone()), &ty, Some(&rule));
        let refused = result.expect_err("a value its rule refuses is not read");
        assert!(builder.live.is_empty(), "{outside} leaked {:?}", builder.live);
        // What a field of that type and rule is refused with, but for the
        // place and the label, which are the field's.
        let mut as_field = field("slot", ty.clone());
        as_field.refinement = Some(rule.clone());
        let of_field = super::refinement_violation("", &as_field, &outside).expect("the field's rule refuses it too");
        assert_eq!((&refused.expected, &refused.found, &refused.rule, &refused.value), (&of_field.expected, &of_field.found, &of_field.rule, &of_field.value), "{outside}");
        assert_eq!((refused.path.as_str(), &refused.label, refused.rule.is_some(), refused.value.as_ref()), ("", &None, true, Some(&outside)), "{outside}");

        let (result, builder) = read(Some(inside.clone()), &ty, Some(&rule));
        assert!(result.is_ok(), "{inside} is inside the rule");
        assert_eq!(builder.live.len(), 1, "{inside}");
        let (result, _) = read(Some(outside.clone()), &ty, None);
        assert!(result.is_ok(), "a parameter with no rule reads {outside}");
    }
    // A value not of its type is refused by its type, and one left out as
    // missing: the rule is asked only of a value that read.
    let rule = Refinement::Between { min: 1, max: 9, message: None };
    let (result, _) = read(Some(json!("many")), &Type::Int, Some(&rule));
    assert_eq!(result.unwrap_err().rule, None);
    let (result, _) = read(None, &Type::Int, Some(&rule));
    assert_eq!(result.unwrap_err().found, PARAMETER_MISSING);
}

/// A field refined by a calc cannot be checked here, where nothing can
/// run the calc. Its value is refused whatever it is, saying so, and is
/// never decoded unchecked (calc refinements, slice 1).
#[test]
fn a_field_refined_by_a_calc_is_refused_whatever_its_value() {
    let rule = corvid_ast::CalcRule { name: "valid_sku".into(), span: Span::new(0, 0), message: None, def_id: Some(9), refuses_empty_text: false };
    for (ty, raw) in [
        (Type::String, json!("SKU-123456")),
        (Type::Int, json!(4)),
        (Type::Bool, json!(true)),
        (Type::Float, json!(1.5)),
        (Type::Struct(DefId(1)), json!({"sku": "a", "quantity": 2})),
        (Type::List(Box::new(Type::Int)), json!([1, 2])),
    ] {
        let mut refined = field("sku", ty);
        refined.refinement = Some(Refinement::Calc(rule.clone()));
        let refused = super::refinement_violation("$.sku", &refined, &raw).unwrap_or_else(|| panic!("{raw} was decoded unchecked"));
        let said = format!("{refused:?}");
        assert!(said.contains("valid_sku") && said.contains("cannot check yet"), "{said}");
    }
}

/// A choice whose options carry no data is read from an option's name, as
/// well as from the object; a choice with data keeps the object alone
/// (docs/proposals/a-plain-choice-is-its-name-in-json.md).
#[test]
fn a_plain_choice_is_read_from_its_name_and_a_choice_with_data_is_not() {
    let span = Span::new(0, 0);
    let plain = |name: &str| IrEnumVariant { name: name.into(), fields: vec![], status: None, span };
    let column = IrType { id: DefId(20), name: "Column".into(), fields: vec![], variants: vec![plain("Planned"), plain("InProgress"), plain("Done")], span };
    let mixed = IrType {
        id: DefId(21),
        name: "Step".into(),
        fields: vec![],
        variants: vec![plain("Wait"), IrEnumVariant { name: "Move".into(), fields: vec![field("to", Type::Int)], status: None, span }],
        span,
    };
    assert!(super::is_plain_choice(&column) && !super::is_plain_choice(&mixed));
    let types = [column, mixed];
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let read = |json: J, id: u32| {
        let mut builder = Counting::default();
        let result = decode(&json, &Type::Struct(DefId(id)), &by_id, UnknownFields::Reject, &mut builder);
        (result, builder)
    };

    // The name, and the object in full or in part, all read as the same option.
    for written in [json!("Done"), json!({"variant": "Done"}), json!({"tag": "variant", "type": "Column", "variant": "Done", "fields": []})] {
        let (result, builder) = read(written.clone(), 20);
        let value = result.unwrap_or_else(|error| panic!("{written} was refused: {error:?}"));
        assert_eq!(builder.live, HashSet::from([value]), "{written}");
    }
    // A name that is not an option is refused, naming the options.
    let (refused, builder) = read(json!("Finished"), 20);
    let said = format!("{:?}", refused.expect_err("`Finished` is not a column"));
    assert!(said.contains("one of Planned, InProgress, Done") && said.contains("Finished"), "{said}");
    assert!(builder.live.is_empty());
    // A choice with an option that carries data has one form, the object, for every option.
    let (refused, _) = read(json!("Wait"), 21);
    assert!(refused.is_err(), "a choice with data was read from a bare name");
    let (accepted, _) = read(json!({"variant": "Wait"}), 21);
    assert!(accepted.is_ok(), "{accepted:?}");
}

fn run_every(json: J, ty: &Type) -> (Result<u32, JsonDecodeError>, Counting) {
    let types = types();
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let mut builder = Counting::default();
    let result = decode_every_refusal(&json, ty, &by_id, UnknownFields::Reject, &mut builder);
    (result, builder)
}

const LINE: Type = Type::Struct(DefId(1));

/// Every refused field of a record is reported, in field order, and every
/// value built for the refused record is released (readiness 166 and 168).
#[test]
fn every_refused_field_is_reported_and_nothing_built_is_kept() {
    let (result, builder) = run_every(json!({ "sku": 7, "quantity": 500, "colour": "red" }), &LINE);
    let error = result.expect_err("three refusals");
    let paths: Vec<&str> = error.refusals().map(|refused| refused.path.as_str()).collect();
    assert_eq!(paths, ["colour", "sku", "quantity"], "{error:?}");
    assert!(builder.live.is_empty(), "every value built is released: {:?}", builder.live);

    let refused_list = |error: &JsonDecodeError| {
        let entries = crate::refused_input::Refused::every_from_decoder(crate::refused_input::Sent::Body, error);
        serde_json::Value::Array(entries.iter().map(|refused| refused.entry()).collect())
    };
    let refused = refused_list(&error);
    assert_eq!(refused[1], json!({ "path": "sku", "in": "body", "label": "Sku", "message": "Write text.", "found": "a number", "rule": "String", "missing": false, "value": 7 }));
    assert_eq!(refused[2]["rule"], "between(1, 99)", "{refused}");
    assert_eq!(refused[2]["found"], "500", "{refused}");

    // A field that is missing is required, and found as nothing.
    let (missing, _) = run_every(json!({ "sku": "A-1" }), &LINE);
    assert_eq!(refused_list(&missing.unwrap_err())[0], json!({ "path": "quantity", "in": "body", "label": "Quantity", "message": "Fill this in.", "found": "nothing", "rule": "Int", "missing": true }));
}

/// Refusals inside a nested record join the outer record's, by path, and
/// the decode that stops at the first is unchanged.
#[test]
fn nested_refusals_join_and_the_first_refusal_decode_is_unchanged() {
    let order = json!({ "id": "x", "lines": [{ "sku": "A", "quantity": 0 }], "tags": {}, "note": null });
    let (every, builder) = run_every(order.clone(), &ORDER);
    let every = every.unwrap_err();
    let paths: Vec<&str> = every.refusals().map(|refused| refused.path.as_str()).collect();
    assert_eq!(paths, ["id", "lines[0].quantity"], "{every:?}");
    assert!(builder.live.is_empty(), "{:?}", builder.live);

    let (first, builder) = run(order, &ORDER);
    let first = first.unwrap_err();
    assert_eq!((first.path.as_str(), first.also.len()), ("id", 0), "{first:?}");
    assert!(builder.live.is_empty());
}

/// Every refused item of a list, and every refused entry of a map, is
/// named, not only the first: a form or request with two bad lines is
/// told about both (readiness 166).
#[test]
fn every_refused_item_of_a_list_and_entry_of_a_map_is_named() {
    let order = json!({
        "id": 1,
        "lines": [{ "sku": "A", "quantity": 0 }, { "sku": "B", "quantity": 3 }, { "sku": 9, "quantity": 100 }],
        "tags": { "a": "one", "b": 2, "c": "three" },
        "note": null
    });
    let (every, builder) = run_every(order.clone(), &ORDER);
    let every = every.unwrap_err();
    let paths: Vec<&str> = every.refusals().map(|refused| refused.path.as_str()).collect();
    assert_eq!(paths, ["lines[0].quantity", "lines[2].sku", "lines[2].quantity", "tags.a", "tags.c"], "{every:?}");
    assert!(builder.live.is_empty(), "every value built is released: {:?}", builder.live);

    // The decode that stops at the first refusal still stops there.
    let (first, builder) = run(order, &ORDER);
    let first = first.unwrap_err();
    assert_eq!((first.path.as_str(), first.also.len()), ("lines[0].quantity", 0), "{first:?}");
    assert!(builder.live.is_empty());

    // A map whose keys are not text is read as [key, value] pairs: a bad
    // key and a bad value in one pair are both named, and so is a later pair.
    let scores = Type::Map(Box::new(Type::Int), Box::new(Type::Int));
    let (every, builder) = run_every(json!([["x", "y"], [1, 2], [3, "z"], [4]]), &scores);
    let every = every.unwrap_err();
    let paths: Vec<&str> = every.refusals().map(|refused| refused.path.as_str()).collect();
    assert_eq!(paths, ["[0][0]", "[0][1]", "[2][1]", "[3]"], "{every:?}");
    assert!(builder.live.is_empty(), "{:?}", builder.live);
}

/// Past MOST_REFUSED the decode stops reading, and says so.
#[test]
fn the_decode_stops_at_the_most_refusals_it_reports() {
    let mut body = serde_json::Map::new();
    for at in 0..(crate::MOST_REFUSED + 30) {
        body.insert(format!("extra_{at:03}"), json!(1));
    }
    let (result, builder) = run_every(J::Object(body), &LINE);
    let error = result.unwrap_err();
    assert_eq!(error.refusals().count(), crate::MOST_REFUSED);
    assert!(error.stopped_at_most);
    assert!(builder.live.is_empty());
}

/// A table's grouped answer: the outermost map, keyed by `String`, is read
/// from `[key, value]` pairs in order, and nothing else is. An ordinary
/// decode still wants an object, so what a person or a program sends is
/// read as before, and a map inside the answer keeps its public form.
#[test]
fn only_the_outermost_map_of_an_answer_reads_text_keys_from_pairs() {
    let types = types();
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let text_keyed = Type::Map(Box::new(Type::String), Box::new(Type::Int));
    let pairs = json!([["Dune", 3], ["Beloved", 1]]);

    let mut builder = Counting::default();
    let root = decode_entries_in_order(&pairs, &text_keyed, &by_id, UnknownFields::Reject, &mut builder).expect("pairs decode in order");
    assert_eq!(builder.live, HashSet::from([root]));

    let mut builder = Counting::default();
    assert!(decode(&pairs, &text_keyed, &by_id, UnknownFields::Reject, &mut builder).is_err(), "an ordinary decode still wants an object");
    assert!(builder.live.is_empty());

    let nested = Type::Map(Box::new(Type::String), Box::new(text_keyed.clone()));
    let mut builder = Counting::default();
    let inner_pairs = json!([["shelf", [["Dune", 3]]]]);
    assert!(decode_entries_in_order(&inner_pairs, &nested, &by_id, UnknownFields::Reject, &mut builder).is_err(), "a map inside keeps its public form");
    assert!(builder.live.is_empty(), "what was built for the refused answer is released");
    let inner_object = json!([["shelf", {"Dune": 3}]]);
    let mut builder = Counting::default();
    let root = decode_entries_in_order(&inner_object, &nested, &by_id, UnknownFields::Reject, &mut builder).expect("the inner map as an object");
    assert_eq!(builder.live, HashSet::from([root]));
}

/// A refusal carries the JSON that was sent at its place, so an answer
/// can show it back: a number as a number, text as text. It carries
/// nothing where nothing was sent, nothing for a key the type does not
/// declare, and never a value that is or can hold a `Secret`.
#[test]
fn a_refusal_carries_what_was_sent_but_never_a_secret() {
    let span = Span::new(0, 0);
    let mut seats = field("seats", Type::Int);
    seats.refinement = Some(Refinement::Between { min: 1, max: 6, message: None });
    let types = vec![
        IrType { id: DefId(30), name: "Login".into(), fields: vec![field("name", Type::String), field("password", Type::Secret)], variants: vec![], span },
        IrType {
            id: DefId(31),
            name: "SignUp".into(),
            fields: vec![field("who", Type::Struct(DefId(30))), seats, field("days", Type::List(Box::new(Type::Int))), field("note", Type::String)],
            variants: vec![],
            span,
        },
    ];
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let sign_up = Type::Struct(DefId(31));
    let refused = |json: J| {
        let mut builder = Counting::default();
        let error = decode_every_refusal(&json, &sign_up, &by_id, UnknownFields::Reject, &mut builder).expect_err("a refused value");
        assert!(!format!("{error:?}").contains("hunter2"), "a secret is in the refusal: {error:?}");
        error.refusals().map(|one| (one.path.clone(), one.value.clone())).collect::<Vec<_>>()
    };
    let carried = |path: &str, value: J| (path.to_string(), Some(value));
    let nothing = |path: &str| (path.to_string(), None);

    // A key the type does not declare, a record that holds a `Secret` sent
    // as text, a number a rule refuses, an item of the wrong kind, and a
    // field that was not sent.
    assert_eq!(
        refused(json!({"extra": 1, "who": "ada", "seats": 0, "days": [1, "two"]})),
        [nothing("extra"), nothing("who"), carried("seats", json!(0)), carried("days[1]", json!("two")), nothing("note")]
    );
    // Beside a `Secret`, a field that holds none is carried; the `Secret`
    // never is, whatever was sent for it.
    assert_eq!(
        refused(json!({"who": {"name": 7, "password": "hunter2"}, "seats": "six", "days": "none", "note": null})),
        [carried("who.name", json!(7)), nothing("who.password"), carried("seats", json!("six")), carried("days", json!("none")), carried("note", J::Null)]
    );
    // The whole value, which can hold a `Secret`, is not carried.
    assert_eq!(refused(json!("hunter2")), [nothing("")]);
    assert!(corvid_ir::holds_secret(&sign_up, &by_id) && !corvid_ir::holds_secret(&Type::List(Box::new(Type::Int)), &by_id));
}

/// A refusal is named as a page names the field it is in: the field's
/// `shown as`, or else the label made from its name. A record names its
/// own fields; an item of a list, and a record sent as the wrong kind of
/// thing, have the label of the field that holds them. A key the type
/// does not declare is named from the key. The whole value has no field,
/// and no label.
#[test]
fn a_refusal_is_named_as_a_page_names_its_field() {
    let span = Span::new(0, 0);
    let shown = |name: &str, ty: Type, label: &str| IrField { label: Some(label.into()), ..field(name, ty) };
    let mut seats = shown("seats", Type::Int, "How many seats");
    seats.refinement = Some(Refinement::Between { min: 1, max: 6, message: None });
    let types = vec![
        IrType { id: DefId(40), name: "Guest".into(), fields: vec![shown("name", Type::String, "Your name"), field("unit_price", Type::Int)], variants: vec![], span },
        IrType {
            id: DefId(41),
            name: "Booking".into(),
            fields: vec![
                field("host", Type::Struct(DefId(40))),
                seats,
                shown("days", Type::List(Box::new(Type::Int)), "Which days"),
                field("guests", Type::List(Box::new(Type::Struct(DefId(40))))),
                field("due_date", Type::String),
            ],
            variants: vec![],
            span,
        },
    ];
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let booking = Type::Struct(DefId(41));
    let labels = |json: J| {
        let mut builder = Counting::default();
        let error = decode_every_refusal(&json, &booking, &by_id, UnknownFields::Reject, &mut builder).expect_err("a refused value");
        error.refusals().map(|one| (one.path.clone(), one.label.clone().unwrap_or_default())).collect::<Vec<_>>()
    };
    let named = |path: &str, label: &str| (path.to_string(), label.to_string());
    assert_eq!(
        labels(json!({
            "stray_key": 1,
            "host": {"name": 7, "unit_price": "x"},
            "seats": 0,
            "days": [1, "two"],
            "guests": [{"name": "Ada", "unit_price": 3}, "nobody"],
        })),
        [
            named("stray_key", "Stray key"),
            // A record names its own fields: a `shown as`, and a name.
            named("host.name", "Your name"),
            named("host.unit_price", "Unit price"),
            // A rule's refusal, by the field's `shown as`.
            named("seats", "How many seats"),
            // An item of a list has the list's label.
            named("days[1]", "Which days"),
            named("guests[1]", "Guests"),
            // A field that was not sent.
            named("due_date", "Due date"),
        ]
    );
    assert_eq!(labels(json!("not a booking")), [named("", "")]);
    // One refusal, the decode that stops at the first, is named too.
    let mut builder = Counting::default();
    let first = decode(&json!({"host": {"name": "Ada", "unit_price": 1}, "seats": "six"}), &booking, &by_id, UnknownFields::Reject, &mut builder).unwrap_err();
    assert_eq!((first.path.as_str(), first.label.as_deref()), ("seats", Some("How many seats")));
}

/// A number refused for an `Int` is named as it was sent, never as the
/// float it was read into: `1e-500` is not `0.0`, `1.00000000000000001`
/// is a fraction, and a whole number too large is shown whole. The value
/// carried is the JSON as sent.
#[test]
fn a_refused_number_is_named_as_it_was_sent() {
    let refused = |text: &str| {
        let sent = crate::sent_json::SentJson::read(text.as_bytes()).unwrap();
        let mut builder = Counting::default();
        sent.reading(|json| decode_every_refusal(json, &Type::Int, &HashMap::new(), UnknownFields::Reject, &mut builder)).expect_err("refused")
    };
    for (number, found, as_sent) in [
        ("1e-500", "the fractional number 1e-500", Some("1e-500")),
        ("1.00000000000000001", "the fractional number 1.00000000000000001", Some("1.00000000000000001")),
        ("18446744073709551617", "the out-of-range integer 18446744073709551617", Some("18446744073709551617")),
        ("9223372036854775808", "the out-of-range integer 9223372036854775808", None),
        ("2.0", "2.0, a whole number written with a decimal point", None),
        ("2.000", "2.000, a whole number written with a decimal point", Some("2.000")),
        ("1e2", "1e2, a whole number written with an exponent", Some("1e2")),
        ("1.5", "the fractional number 1.5", None),
    ] {
        let error = refused(number);
        assert_eq!(error.found, found, "`{number}`");
        assert_eq!(error.value_as_sent.as_deref(), as_sent, "`{number}`");
    }
    // `-0` is a whole number written plainly, which an `Int` takes.
    let sent = crate::sent_json::SentJson::read(b"-0").unwrap();
    let mut builder = Counting::default();
    assert!(sent.reading(|json| decode(json, &Type::Int, &HashMap::new(), UnknownFields::Reject, &mut builder)).is_ok());
}

#[test]
fn a_float_sent_a_number_that_reads_as_zero_is_refused_as_sent() {
    let read = |text: &str| {
        let sent = crate::sent_json::SentJson::read(text.as_bytes()).unwrap();
        let mut builder = Counting::default();
        sent.reading(|json| decode_every_refusal(json, &Type::Float, &HashMap::new(), UnknownFields::Reject, &mut builder)).map(|_| ())
    };
    for number in ["1e-500", "-1e-500", "2e-324"] {
        let error = read(number).expect_err(number);
        assert_eq!(error.found, format!("the number {number}, too near zero to hold"), "`{number}`");
        assert_eq!(error.value_as_sent.as_deref(), Some(number), "`{number}`");
        assert_eq!(error.why.message(), "Write 0, or a number no nearer to zero than 5e-324.", "`{number}`");
    }
    for number in ["0", "-0", "0.0", "-0.0", "0e5", "0.000", "1e-320", "5e-324", "0.1"] {
        assert!(read(number).is_ok(), "`{number}`");
    }
    // A `Value` not read from text has no text to read: it is taken as held.
    let mut builder = Counting::default();
    assert!(decode(&serde_json::json!(0.0), &Type::Float, &HashMap::new(), UnknownFields::Reject, &mut builder).is_ok());
}

/// An uncertain value's refusal names its key as every refusal names one:
/// `confidence` at the top, `[0].confidence` in a list, never
/// `.confidence`.
#[test]
fn an_uncertain_values_refusal_names_its_key_as_a_field_is_named() {
    let uncertain = Type::Uncertain(Box::new(Type::Int));
    let path = |json: J, ty: &Type| {
        let mut builder = Counting::default();
        decode(&json, ty, &HashMap::new(), UnknownFields::Reject, &mut builder).unwrap_err().path
    };
    assert_eq!(path(json!({"value": 1, "confidence": 2}), &uncertain), "confidence");
    assert_eq!(path(json!({"value": "one", "confidence": 0.5}), &uncertain), "value");
    assert_eq!(path(json!({"value": 1, "confidence": 0.5, "note": 1}), &uncertain), "note");
    let list = Type::List(Box::new(uncertain.clone()));
    assert_eq!(path(json!([{"value": 1, "confidence": 2}]), &list), "[0].confidence");
}

/// A number too large to hold, which the reader keeps as text with a
/// stand-in zero, is refused wherever it is read, with the sentence a
/// query gets, and the stand-in is never taken: not by a `Float`, an
/// `Int`, an `Option`, a `JsonValue` nor an uncertain value's confidence.
#[test]
fn a_number_too_large_to_hold_is_refused_where_it_is_read() {
    let read = |text: &str, ty: &Type| {
        let sent = crate::sent_json::SentJson::read(text.as_bytes()).unwrap();
        let mut builder = Counting::default();
        sent.reading(|json| decode_every_refusal(json, ty, &HashMap::new(), UnknownFields::Reject, &mut builder)).map(|_| ())
    };
    let long = format!("1{}", "0".repeat(399));
    for number in ["1e400", "-1e400", "1e999999", long.as_str()] {
        let error = read(number, &Type::Float).expect_err(number);
        assert_eq!(error.found, format!("the number {number}, too large to hold"), "`{number}`");
        assert_eq!(error.value_as_sent.as_deref(), Some(number), "`{number}`");
        assert_eq!(error.why, Why::not_a_float(number), "`{number}`");
        assert_eq!(error.why.message(), "Write a number between -1.7976931348623157e308 and 1.7976931348623157e308.", "`{number}`");

        let error = read(number, &Type::Int).expect_err(number);
        assert_eq!(error.found, format!("the out-of-range integer {number}"), "`{number}`");
        assert_eq!(error.value_as_sent.as_deref(), Some(number), "`{number}`");
        assert_eq!(error.why.message(), "Write a whole number between -9223372036854775808 and 9223372036854775807.", "`{number}`");

        let error = read(number, &Type::Option(Box::new(Type::Float))).expect_err(number);
        assert_eq!(error.value_as_sent.as_deref(), Some(number), "`{number}`");

        let error = read(&format!(r#"{{"data": [1, {number}]}}"#), &Type::JsonValue).expect_err(number);
        assert_eq!((error.path.as_str(), error.found.as_str()), ("data[1]", format!("the number {number}, too large to hold").as_str()), "`{number}`");
        assert_eq!(error.value_as_sent.as_deref(), Some(number), "`{number}`");
        assert_eq!(error.why, Why::NotA(Kind::NumberInRange), "`{number}`");

        let uncertain = Type::Uncertain(Box::new(Type::Int));
        let error = read(&format!(r#"{{"value": 1, "confidence": {number}}}"#), &uncertain).expect_err(number);
        assert_eq!(error.path, "confidence", "`{number}`");
    }
    // A `JsonValue` with no number too large is taken as before.
    assert!(read(r#"{"data": [1, 1e-5, 1.7976931348623157e308]}"#, &Type::JsonValue).is_ok());
    // An uncertain value's confidence of zero is still taken; one too near
    // zero to hold is not taken for zero.
    let uncertain = Type::Uncertain(Box::new(Type::Int));
    assert!(read(r#"{"value": 1, "confidence": 0.0}"#, &uncertain).is_ok());
    assert!(read(r#"{"value": 1, "confidence": 1e-500}"#, &uncertain).is_err());
}

/// What reading `text`, a JSON body, as `ty` gives: the refusal, or nothing.
fn read_as_sent(text: &str, ty: &Type) -> Result<(), JsonDecodeError> {
    let types = types();
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let sent = crate::sent_json::SentJson::read(text.as_bytes()).unwrap();
    let mut builder = Counting::default();
    let read = sent.reading(|json| decode_every_refusal(json, ty, &by_id, UnknownFields::Reject, &mut builder)).map(|_| ());
    assert!(read.is_ok() || builder.live.is_empty(), "`{text}`: a refused value leaves nothing built");
    read
}

/// `-0` is the whole number 0, and a field's rule is held on it: it is
/// refused with the entry `0` gets, naming the number as it was sent.
/// Before, the rule measured the number through a reading that had no
/// whole number for `-0` (a `Value` holds it as the float `-0.0`), took
/// that for nothing to measure, and the handler ran with 0.
#[test]
fn minus_zero_is_held_to_a_fields_range() {
    let line = Type::Struct(DefId(1));
    let zero = read_as_sent(r#"{"sku": "a", "quantity": 0}"#, &line).expect_err("0 is outside 1 to 99");
    let minus_zero = read_as_sent(r#"{"sku": "a", "quantity": -0}"#, &line).expect_err("-0 is 0, outside 1 to 99");
    assert_eq!(minus_zero.path, "quantity");
    assert_eq!(minus_zero.rule.as_deref(), Some("between(1, 99)"));
    assert_eq!((&minus_zero.expected, &minus_zero.why, &minus_zero.label), (&zero.expected, &zero.why, &zero.label));
    assert_eq!(minus_zero.why.message(), "Write a number between 1 and 99.");
    assert_eq!((minus_zero.found.as_str(), minus_zero.value_as_sent.as_deref()), ("-0", Some("-0")));
    // Inside a list of records too, at its own path.
    let order = read_as_sent(r#"{"id": 1, "lines": [{"sku": "a", "quantity": 1}, {"sku": "b", "quantity": -0}], "tags": {}}"#, &ORDER).expect_err("-0");
    assert_eq!((order.path.as_str(), order.found.as_str()), ("lines[1].quantity", "-0"));
}

/// Every way a JSON number can be written, sent to an `Int` held to
/// `between(1, 30)`, as a record's field, as an optional field and as an
/// action's own parameter: it is the whole number it reads as and inside
/// the range, or it is refused. None is taken unmeasured.
#[test]
fn every_number_shape_is_held_to_an_ints_range() {
    const RANGE: &str = "Write a number between 1 and 30.";
    const WHOLE: &str = "Write a whole number.";
    const NO_POINT: &str = "Write a whole number, with no decimal point.";
    // Whole numbers no `Int` holds, told the place's own range.
    const TOO_LARGE: &[&str] = &["12345678901234567890123", "9223372036854775808", "1.0e400"];
    let rule = Refinement::Between { min: 1, max: 30, message: None };
    let mut n = field("n", Type::Int);
    n.refinement = Some(rule.clone());
    let mut maybe = field("maybe", Type::Option(Box::new(Type::Int)));
    maybe.refinement = Some(rule.clone());
    let pick = IrType { id: DefId(9), name: "Pick".into(), fields: vec![n], variants: vec![], span: Span::new(0, 0) };
    let perhaps = IrType { id: DefId(10), name: "Perhaps".into(), fields: vec![maybe], variants: vec![], span: Span::new(0, 0) };
    let by_id: HashMap<DefId, &IrType> = [(pick.id, &pick), (perhaps.id, &perhaps)].into_iter().collect();
    let read = |text: String, ty: &Type, own_rule: Option<&Refinement>| {
        let sent = crate::sent_json::SentJson::read(text.as_bytes()).unwrap();
        let mut builder = Counting::default();
        sent.reading(|json| decode_parameter_every_refusal(Some(json), ty, own_rule, &by_id, UnknownFields::Reject, &mut builder)).map(|_| ())
    };
    for (number, told) in [
        ("1", None),
        ("30", None),
        ("-0", Some(RANGE)),
        ("0", Some(RANGE)),
        ("31", Some(RANGE)),
        ("-1", Some(RANGE)),
        ("-0.0", Some(NO_POINT)),
        ("0.0", Some(NO_POINT)),
        ("30.0", Some(NO_POINT)),
        ("31.0", Some(NO_POINT)),
        ("1e0", Some(WHOLE)),
        ("1E+0", Some(WHOLE)),
        ("-0e0", Some(WHOLE)),
        ("2.5", Some(WHOLE)),
        ("12345678901234567890123", Some(RANGE)),
        ("9223372036854775808", Some(RANGE)),
        ("1.0e400", Some(RANGE)),
    ] {
        let as_field = read(format!(r#"{{"n": {number}}}"#), &Type::Struct(DefId(9)), None);
        let as_optional_field = read(format!(r#"{{"maybe": {number}}}"#), &Type::Struct(DefId(10)), None);
        let as_parameter = read(number.to_string(), &Type::Int, Some(&rule));
        let as_optional_parameter = read(number.to_string(), &Type::Option(Box::new(Type::Int)), Some(&rule));
        for (place, read) in [("a field", as_field), ("an optional field", as_optional_field), ("a parameter", as_parameter), ("an optional parameter", as_optional_parameter)] {
            assert_eq!(read.as_ref().err().map(|error| error.why.message()).as_deref(), told, "`{number}` as {place}");
            if told == Some(RANGE) && !TOO_LARGE.contains(&number) {
                let error = read.unwrap_err();
                assert_eq!((error.rule.as_deref(), error.found.as_str()), (Some("between(1, 30)"), number), "`{number}` as {place}");
            }
        }
    }
    // An optional value that was not sent, or sent as `null`, passes.
    assert!(read("{}".to_string(), &Type::Struct(DefId(10)), None).is_ok());
    assert!(read("null".to_string(), &Type::Option(Box::new(Type::Int)), Some(&rule)).is_ok());
}

/// The rule's check reads a number the way the decoder does, whatever
/// holds it: a `Value` that was not read from text holds `-0` as the float
/// `-0.0`, which is no `Int`, and the check refuses it as the decoder does
/// and never passes it unmeasured.
#[test]
fn a_number_an_int_does_not_read_is_never_passed_by_its_rule() {
    let rule = Refinement::Between { min: 1, max: 30, message: None };
    let mut n = field("n", Type::Int);
    n.refinement = Some(rule.clone());
    for unread in [json!(-0.0), json!(0.0), json!(2.5), json!(1e30), json!(u64::MAX)] {
        let mut builder = Counting::default();
        let decoded = decode(&unread, &Type::Int, &HashMap::new(), UnknownFields::Reject, &mut builder).expect_err("no Int");
        let by_field = super::refinement_violation("n", &n, &unread).unwrap_or_else(|| panic!("{unread} was passed unmeasured"));
        let by_parameter = super::parameter_refinement_violation(&Type::Int, Some(&rule), &unread).unwrap_or_else(|| panic!("{unread} was passed unmeasured"));
        assert_eq!((&by_field.found, &by_field.why), (&decoded.found, &decoded.why), "{unread}");
        assert_eq!((&by_parameter.found, &by_parameter.why), (&decoded.found, &decoded.why), "{unread}");
        assert_eq!(by_field.rule, None, "{unread}: refused as no whole number, not by the rule");
    }
    assert!(super::refinement_violation("n", &n, &json!(30)).is_none());
    assert_eq!(super::refinement_violation("n", &n, &json!(0)).and_then(|refused| refused.rule).as_deref(), Some("between(1, 30)"));
}

/// A `Decimal` arrives as its text and is measured by its digits: zero
/// however it is written is outside `between(1, 30)`, and so is a number
/// a hair over the range or far too long for a float to tell apart.
#[test]
fn every_number_shape_is_held_to_a_decimals_range() {
    let decimal = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
    let rule = Refinement::DecimalBetween { min: decimal("1"), max: decimal("30"), message: None };
    let mut amount = field("amount", Type::Decimal);
    amount.refinement = Some(rule.clone());
    for inside in ["1", "1.0", "30", "30.0", "30.000", "5"] {
        assert!(super::refinement_violation("amount", &amount, &json!(inside)).is_none(), "{inside}");
        assert!(super::parameter_refinement_violation(&Type::Decimal, Some(&rule), &json!(inside)).is_none(), "{inside}");
    }
    for outside in ["-0", "0", "-0.0", "0.0", "0.999", "31", "31.0", "30.000000000000000000001", "12345678901234567890123"] {
        let refused = super::refinement_violation("amount", &amount, &json!(outside)).unwrap_or_else(|| panic!("{outside} was passed unmeasured"));
        assert_eq!(refused.why.message(), "Write a number between 1 and 30.", "{outside}");
        assert!(super::parameter_refinement_violation(&Type::Decimal, Some(&rule), &json!(outside)).is_some(), "{outside}");
    }
    // A number where an amount's text is wanted is refused before any
    // rule, and named as it was sent, never as the float it was read
    // into: `-0` is not `-0.0`, and a long number keeps its digits.
    for number in ["-0", "0", "30.0", "30.000000000000000000001", "12345678901234567890123", "1.0e400"] {
        let error = read_as_sent(number, &Type::Decimal).expect_err(number);
        assert_eq!(error.why, Why::NotA(Kind::AmountAsText), "{number}");
        assert_eq!(error.found, format!("the number {number}; a Decimal is written as a string, such as \"19.99\", so no digit is lost"), "{number}");
    }
}

/// A refused value that can hold a `Secret` is not carried when the record
/// with the secret is inside a `Conflict`, on its own or in a field.
#[test]
fn a_refused_conflict_does_not_carry_the_secret_in_its_row() {
    let span = Span::new(0, 0);
    let types = [
        IrType { id: DefId(60), name: "Login".into(), fields: vec![field("name", Type::String), field("password", Type::Secret)], variants: vec![], span },
        IrType { id: DefId(61), name: "Book".into(), fields: vec![field("title", Type::String)], variants: vec![], span },
    ];
    let by_id: HashMap<DefId, &IrType> = types.iter().map(|t| (t.id, t)).collect();
    let conflict = |id| Type::Conflict(Box::new(Type::Struct(DefId(id))), corvid_types::ConflictCases::ALL);
    let refused = |json: J, ty: &Type| {
        let mut builder = Counting::default();
        decode_every_refusal(&json, ty, &by_id, UnknownFields::Reject, &mut builder).expect_err("a refused value")
    };
    for sent in [json!([{"name": "ada", "password": "hunter2"}]), json!("hunter2"), json!({"variant": "Changed", "fields": ["hunter2"]})] {
        for ty in [conflict(60), Type::List(Box::new(conflict(60))), Type::Option(Box::new(conflict(60)))] {
            let error = refused(sent.clone(), &ty);
            assert!(!format!("{error:?}").contains("hunter2"), "{sent} read as {ty:?}: {error:?}");
        }
    }
    // One whose row holds no secret is still shown back.
    assert_eq!(refused(json!("a title"), &conflict(61)).refusals().next().unwrap().value, Some(json!("a title")));
}
