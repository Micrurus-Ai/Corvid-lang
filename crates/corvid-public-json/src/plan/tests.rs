use super::*;
use crate::{decode, UnknownFields, ValueBuilder};

fn field(name: &str, ty: Type) -> IrField {
    IrField { name: name.into(), ty, refinement: None, label: None, json_key: None, span: Span::new(0, 0) }
}

/// `Line { sku: Tainted<String>, quantity: Int where between(1, 99) }`,
/// `Order { lines: List<Line>, tags: Map<String, List<Int>>, note: Option<Option<String>>,
///          outcome: Result<Outcome, String>, origin: Tainted<Option<Int>> }`,
/// `Outcome = Saved(Int) | Changed(Line)`.
fn decls() -> Vec<IrType> {
    let span = Span::new(0, 0);
    let mut quantity = field("quantity", Type::Int);
    quantity.label = Some("Copies ordered".into());
    quantity.json_key = Some("count".into());
    quantity.refinement = Some(Refinement::Between { min: 1, max: 99, message: None });
    let mut sku = field("sku", Type::Tainted(Box::new(Type::String)));
    sku.refinement = Some(Refinement::LenBetween { min: 1, max: 8, message: None });
    vec![
        IrType { id: DefId(2), name: "Order".into(), fields: vec![
            field("lines", Type::List(Box::new(Type::Struct(DefId(1))))),
            field("tags", Type::Map(Box::new(Type::String), Box::new(Type::List(Box::new(Type::Int))))),
            field("note", Type::Option(Box::new(Type::Option(Box::new(Type::String))))),
            field("outcome", Type::Result(Box::new(Type::Struct(DefId(3))), Box::new(Type::String))),
            field("origin", Type::Tainted(Box::new(Type::Option(Box::new(Type::Int))))),
        ], variants: vec![], span },
        IrType { id: DefId(1), name: "Line".into(), fields: vec![sku, quantity], variants: vec![], span },
        IrType { id: DefId(3), name: "Outcome".into(), fields: vec![], variants: vec![
            IrEnumVariant { name: "Saved".into(), fields: vec![field("shelf", Type::Int)], status: None, span },
            IrEnumVariant { name: "Changed".into(), fields: vec![field("line", Type::Struct(DefId(1)))], status: None, span },
        ], span },
    ]
}

const ORDER: Type = Type::Struct(DefId(2));

#[test]
fn a_plan_reads_back_exactly_as_written() {
    let decls = decls();
    let by_id: HashMap<DefId, &IrType> = decls.iter().map(|t| (t.id, t)).collect();
    let types: Vec<IrType> = reachable_types(&ORDER, &by_id).into_iter().cloned().collect();
    assert_eq!(types.iter().map(|t| t.id).collect::<Vec<_>>(), vec![DefId(2), DefId(1), DefId(3)]);
    let shapes = builder_shapes(&ORDER, &by_id).into_iter().enumerate().map(|(i, s)| (s, i as u32)).collect();
    let plan = DecodePlan {
        root: ORDER,
        types,
        shapes,
        owning_maps: vec![
            Type::Map(Box::new(Type::String), Box::new(Type::List(Box::new(Type::Int)))),
            // An uncertain value's type is written and read back by name.
            Type::Map(Box::new(Type::String), Box::new(Type::Uncertain(Box::new(Type::Int)))),
        ],
    };
    let read = DecodePlan::from_text(&plan.to_text().expect("writes")).expect("reads");
    assert_eq!(read.root, plan.root);
    assert_eq!(read.shapes, plan.shapes);
    assert_eq!(read.owning_maps, plan.owning_maps);
    for (a, b) in read.types.iter().zip(&plan.types) {
        assert_eq!((a.id, &a.name), (b.id, &b.name));
        let fields = |t: &IrType| t.fields.iter().chain(t.variants.iter().flat_map(|v| &v.fields))
            .map(|f| (f.name.clone(), f.ty.clone(), f.refinement.clone(), f.label.clone(), f.key().to_string())).collect::<Vec<_>>();
        assert_eq!(fields(a), fields(b));
        assert_eq!(a.variants.iter().map(|v| &v.name).collect::<Vec<_>>(), b.variants.iter().map(|v| &v.name).collect::<Vec<_>>());
    }
}

/// A case that names its status keeps it through the plan a built
/// program carries, and a plan whose cases name none is written as before.
#[test]
fn a_cases_status_reads_back_and_a_plan_without_one_is_unchanged() {
    let span = Span::new(0, 0);
    let error = |status: Option<u16>| IrType { id: DefId(9), name: "LendError".into(), fields: vec![], variants: vec![
        IrEnumVariant { name: "NotFound".into(), fields: vec![], status, span },
        IrEnumVariant { name: "Banned".into(), fields: vec![], status: None, span },
    ], span };
    let plan = |status| DecodePlan { root: Type::Struct(DefId(9)), types: vec![error(status)], shapes: BTreeMap::new(), owning_maps: vec![] };
    let marked = plan(Some(404)).to_text().expect("writes");
    let read = DecodePlan::from_text(&marked).expect("reads");
    assert_eq!(read.types[0].variants.iter().map(|v| v.status).collect::<Vec<_>>(), vec![Some(404), None]);
    let unmarked = plan(None).to_text().expect("writes");
    assert!(!unmarked.contains("status"), "{unmarked}");
    assert!(DecodePlan::from_text(&marked.replace("404", "\"x\"")).is_err());
}

/// A range of decimals is written with each bound's exact text, and a
/// plan whose range does not read is an error: a built program never
/// takes it for a field with no rule.
#[test]
fn a_decimal_range_reads_back_with_its_bounds_as_written() {
    let decimal = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
    let mut amount = field("amount", Type::Decimal);
    amount.refinement = Some(Refinement::DecimalBetween { min: decimal("0.01"), max: decimal("100000.00"), message: None });
    let invoice = IrType { id: DefId(7), name: "Invoice".into(), fields: vec![amount], variants: vec![], span: Span::new(0, 0) };
    let plan = DecodePlan { root: Type::Struct(DefId(7)), types: vec![invoice], shapes: BTreeMap::new(), owning_maps: vec![] };
    let text = plan.to_text().expect("writes");
    assert!(text.contains(r#""decimal_between":["0.01","100000.00"]"#), "{text}");
    let read = DecodePlan::from_text(&text).expect("reads");
    let rule = read.types[0].fields[0].refinement.clone().expect("the rule is kept");
    assert!(matches!(rule, Refinement::DecimalBetween { .. }));
    assert_eq!(rule.describe(), "between(0.01, 100000.00)");
    for broken in [r#"["0.01"]"#, r#"[0.01,100000]"#, r#"["0.01","1e5"]"#] {
        let text = text.replace(r#"["0.01","100000.00"]"#, broken);
        let error = DecodePlan::from_text(&text).err().unwrap_or_else(|| panic!("{broken} was read as a plan"));
        assert!(error.contains("is not two decimals"), "{error}");
    }
}

/// A bound on decimal places is written as its number, beside the range
/// it is joined to when there is one, and reads back as the same rule. A
/// plan whose places do not read is an error, never a field with a range
/// alone or with no rule.
#[test]
fn decimal_places_read_back_alone_and_joined_to_a_range() {
    let decimal = |text: &str| corvid_decimal::Decimal::parse(text).unwrap();
    let alone = Refinement::AtMostPlaces { places: 0, range: None, message: None };
    let joined = Refinement::AtMostPlaces { places: 2, range: Some(corvid_ast::DecimalRange { min: decimal("0.01"), max: decimal("100000.00") }), message: None };
    let mut count = field("count", Type::Decimal);
    count.refinement = Some(alone.clone());
    let mut amount = field("amount", Type::Decimal);
    amount.refinement = Some(joined.clone());
    let invoice = IrType { id: DefId(7), name: "Invoice".into(), fields: vec![count, amount], variants: vec![], span: Span::new(0, 0) };
    let plan = DecodePlan { root: Type::Struct(DefId(7)), types: vec![invoice], shapes: BTreeMap::new(), owning_maps: vec![] };
    let text = plan.to_text().expect("writes");
    assert!(text.contains(r#""at_most_places":0"#) && text.contains(r#""at_most_places":2"#) && text.contains(r#""decimal_between":["0.01","100000.00"]"#), "{text}");
    let read = DecodePlan::from_text(&text).expect("reads");
    let rules: Vec<_> = read.types[0].fields.iter().map(|field| field.refinement.clone().expect("the rule is kept")).collect();
    assert_eq!(rules, [alone, joined]);
    assert_eq!(rules[1].describe(), "between(0.01, 100000.00) and at_most_places(2)");
    for broken in [r#""at_most_places":29"#, r#""at_most_places":-1"#, r#""at_most_places":"2""#, r#""at_most_places":2.5"#] {
        let text = text.replace(r#""at_most_places":2"#, broken);
        let error = DecodePlan::from_text(&text).err().unwrap_or_else(|| panic!("{broken} was read as a plan"));
        assert!(error.contains("is not a number of decimal places"), "{error}");
    }
}

#[test]
fn a_type_without_a_plan_form_is_refused_by_name() {
    let plan = DecodePlan { root: Type::Stream(Box::new(Type::Int)), types: vec![], shapes: BTreeMap::new(), owning_maps: vec![] };
    let error = plan.to_text().expect_err("streams have no plan form");
    assert!(error.contains("Stream<Int>"), "{error}");
}

#[test]
fn every_text_scalar_type_has_a_plan_form() {
    for name in crate::text_scalar::NAMES {
        let ty = corvid_types::Type::compiler_known(name).expect("a text scalar is a compiler-known type");
        let root = Type::List(Box::new(Type::Option(Box::new(ty))));
        let plan = DecodePlan { root: root.clone(), types: vec![], shapes: BTreeMap::new(), owning_maps: vec![] };
        let read = DecodePlan::from_text(&plan.to_text().expect("writes")).expect("reads");
        assert_eq!(read.root, root);
    }
}

/// Records each shape the decoder asks for.
#[derive(Default)]
struct Recording(Vec<Shape>);

impl ValueBuilder for Recording {
    type Value = ();
    fn int(&mut self, _: i64) {}
    fn float(&mut self, _: f64) {}
    fn string(&mut self, _: &str) {}
    fn bool(&mut self, _: bool) {}
    fn nothing(&mut self) {}
    fn none(&mut self, option: &Type) { self.0.push(Shape::Type(option.clone())) }
    fn some(&mut self, option: &Type, _: ()) { self.0.push(Shape::Type(option.clone())) }
    fn list(&mut self, list: &Type, _: Vec<()>) { self.0.push(Shape::Type(list.clone())) }
    fn map(&mut self, map: &Type, _: Vec<((), ())>) { self.0.push(Shape::Type(map.clone())) }
    fn ok(&mut self, result: &Type, _: ()) { self.0.push(Shape::Type(result.clone())) }
    fn err(&mut self, result: &Type, _: ()) { self.0.push(Shape::Type(result.clone())) }
    fn record(&mut self, record: &IrType, _: Vec<()>) { self.0.push(Shape::Record(record.id)) }
    fn variant(&mut self, sum: &IrType, index: usize, _: Vec<()>) { self.0.push(Shape::Variant(sum.id, index as u32)) }
    fn json(&mut self, _: &J) {}
    fn text_scalar(&mut self, _: crate::text_scalar::TextScalar) {}
}

#[test]
fn the_plan_names_every_shape_the_decoder_builds() {
    let decls = decls();
    let by_id: HashMap<DefId, &IrType> = decls.iter().map(|t| (t.id, t)).collect();
    let planned: HashSet<Shape> = builder_shapes(&ORDER, &by_id).into_iter().collect();
    let inputs = [
        json!({"lines": [{"sku": "a", "count": 2}], "tags": {"x": [1, 2]}, "note": "n",
               "outcome": {"ok": {"variant": "Changed", "fields": [{"sku": "b", "count": 3}]}}, "origin": 4}),
        json!({"lines": [], "tags": {}, "note": null, "outcome": {"err": "no"}, "origin": null}),
        // `note` is absent; an absent `Option` field decodes as `None`.
        json!({"lines": [], "tags": {}, "outcome": {"ok": {"variant": "Saved", "fields": [1]}}, "origin": null}),
    ];
    for input in inputs {
        let mut recording = Recording::default();
        decode(&input, &ORDER, &by_id, UnknownFields::Reject, &mut recording).expect("decodes");
        for shape in recording.0 {
            assert!(planned.contains(&shape), "{shape:?} built for {input} is not in the plan");
        }
    }
}

/// A field refined by a calc is written with its rule, and read back with
/// it, so encoding a value of the type needs no rule, and a decoder that
/// cannot run the rule still refuses every value of the field.
#[test]
fn a_calc_rule_is_carried_by_name_and_still_refused_when_decoded() {
    let span = Span::new(0, 0);
    let mut sku = field("sku", Type::String);
    sku.refinement = Some(Refinement::Calc(corvid_ast::CalcRule {
        name: "valid_sku".into(),
        span,
        message: Some("Use the format SKU-123456".into()),
        def_id: Some(7),
        refuses_empty_text: true,
    }));
    let record = IrType { id: DefId(9), name: "Order".into(), fields: vec![sku], variants: vec![], span };
    let plan = DecodePlan { root: Type::Struct(DefId(9)), types: vec![record], shapes: BTreeMap::new(), owning_maps: vec![] };
    let read = DecodePlan::from_text(&plan.to_text().expect("writes")).expect("reads");
    let field = &read.types[0].fields[0];
    assert_eq!(field.refinement, plan.types[0].fields[0].refinement);
    let refused = crate::refinement_violation("$.sku", field, &json!("SKU-123456")).expect("a decoder cannot run the rule");
    assert!(refused.to_string().contains("valid_sku"), "{refused}");
}

/// A built program's table row may hold an embedding, so its plan names
/// the model, its length and its identity, and reads them back.
#[test]
fn an_embedding_reads_back_with_its_model() {
    let embedding = Type::Option(Box::new(Type::Embedding(corvid_types::EmbeddingOf { model: "minilm".into(), dimension: 2, identity: "abc".into() })));
    let plan = DecodePlan { root: embedding.clone(), types: vec![], shapes: BTreeMap::new(), owning_maps: vec![] };
    let read = DecodePlan::from_text(&plan.to_text().expect("writes")).expect("reads");
    assert_eq!(read.root, embedding);
}

/// Every record a type can hold is reached, whatever holds it.
#[test]
fn a_record_inside_a_conflict_is_reached() {
    let decls = decls();
    let by_id: HashMap<DefId, &IrType> = decls.iter().map(|t| (t.id, t)).collect();
    let conflict = Type::Conflict(Box::new(ORDER), corvid_types::ConflictCases::ALL);
    let reached = |ty: &Type| reachable_types(ty, &by_id).iter().map(|t| t.id).collect::<Vec<_>>();
    assert_eq!(reached(&conflict), reached(&ORDER));
    assert_eq!(reached(&Type::Upload(Box::new(ORDER))), [], "the type in `Upload<Pdf>` names a format");
}

/// A plan carries a search result, so a built job runner can be held to
/// what the one decoder does with one: a list of them reads as `[]`, and
/// an item is refused at its own place, by its own name.
#[test]
fn a_search_result_reads_back_and_its_item_is_refused_at_its_place() {
    let decls = decls();
    let by_id: HashMap<DefId, &IrType> = decls.iter().map(|t| (t.id, t)).collect();
    let root = Type::List(Box::new(Type::Ranked(Box::new(Type::Struct(DefId(1))))));
    let types: Vec<IrType> = reachable_types(&root, &by_id).into_iter().cloned().collect();
    assert_eq!(types.iter().map(|t| t.id).collect::<Vec<_>>(), vec![DefId(1)], "the item's record is carried");
    let plan = DecodePlan { root: root.clone(), types, shapes: BTreeMap::new(), owning_maps: vec![] };
    let read = DecodePlan::from_text(&plan.to_text().expect("writes")).expect("reads");
    assert_eq!(read.root, root);
    let read_by_id = read.types_by_id();
    let mut builder = Recording(Vec::new());
    assert!(decode(&serde_json::json!([]), &read.root, &read_by_id, UnknownFields::Reject, &mut builder).is_ok(), "no item, nothing to refuse");
    let refused = decode(&serde_json::json!([{"item": {"sku": "a", "count": 1}, "score": 0.5}]), &read.root, &read_by_id, UnknownFields::Reject, &mut builder)
        .expect_err("a search result has no JSON form");
    assert_eq!(refused.message(), "at `[0]`: expected a type with a JSON form (`Ranked<Line>` has none), found an object");
}
