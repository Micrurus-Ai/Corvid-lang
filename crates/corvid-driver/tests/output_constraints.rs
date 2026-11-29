//! Generation constrained to declared types, G1: the reply schema every
//! kind of Corvid type sends a model is one a local model's generation can
//! be held to exactly, and the constraint allows the public JSON form of a
//! value of the type and refuses near misses. The schemas come from the
//! same builder hosted providers are sent.
#![cfg(feature = "local-models")]

use corvid_driver::compile_to_ir_with_config_at_path;
use corvid_models::OutputConstraint;
use std::collections::HashMap;

const PROGRAM: &str = "\
type Tone:
    | Warm
    | Harsh(reason: String)

type Review:
    summary: String
    stars: Int
    score: Float
    liked: Bool
    tags: List<String>
    counts: Map<String, Int>
    note: Option<String>
    tone: Tone
    price: Decimal
    took: Duration
    at: Instant
    currency: Currency
    time_zone: TimeZone
    locale: Locale
    data: Bytes

prompt judge(text: String) -> Review:
    \"Judge {text}\"

prompt check(text: String) -> Result<Int, String>:
    \"Check {text}\"

prompt tags(text: String) -> List<Tone>:
    \"Tags for {text}\"
";

fn constraints() -> HashMap<String, OutputConstraint> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.cor");
    std::fs::write(&path, PROGRAM).unwrap();
    let ir = compile_to_ir_with_config_at_path(PROGRAM, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let types: HashMap<_, _> = ir.types.iter().map(|t| (t.id, t)).collect();
    ir.prompts
        .iter()
        .map(|prompt| {
            let schema = corvid_prompt_format::reply_schema(&prompt.return_ty, &types).expect("a typed reply");
            let constraint = OutputConstraint::new(&schema).unwrap_or_else(|e| panic!("`{}`: {e}\n{schema:#}", prompt.name));
            (prompt.name.clone(), constraint)
        })
        .collect()
}

#[test]
fn every_kind_of_type_is_enforced_exactly() {
    let constraints = constraints();
    // Written as Corvid writes public JSON: keys sorted.
    let review = public(r#"{"summary":"Good","stars":4,"score":0.5,"liked":true,"tags":["a"],"counts":{"x":1},"note":null,"tone":{"tag":"variant","type":"Tone","variant":"Warm"},"price":"19.99","took":"PT1H30M","at":"2026-07-11T08:30:00Z","currency":"EUR","time_zone":"Europe/Berlin","locale":"de-DE","data":"3q2-7w"}"#);
    assert!(constraints["judge"].accepts(&review), "the public JSON of a Review");
    for (field, wrong) in [
        ("\"price\":\"19.99\"", "\"price\":\"nineteen\""),
        ("\"took\":\"PT1H30M\"", "\"took\":\"P1D\""),
        ("\"currency\":\"EUR\"", "\"currency\":\"euro\""),
        ("\"stars\":4", "\"stars\":4.5"),
        ("\"variant\":\"Warm\"", "\"variant\":\"Cold\""),
    ] {
        assert!(!constraints["judge"].accepts(&review.replace(field, wrong)), "{wrong} is refused");
    }
    assert!(constraints["check"].accepts(&public(r#"{"tag":"ok","ok":3}"#)));
    assert!(constraints["check"].accepts(&public(r#"{"tag":"err","err":"no"}"#)));
    assert!(!constraints["check"].accepts(&public(r#"{"tag":"ok","ok":"3"}"#)));
    assert!(constraints["tags"].accepts("[]"));
}

/// `json` as Corvid writes it: compact, with sorted keys.
fn public(json: &str) -> String {
    serde_json::from_str::<serde_json::Value>(json).unwrap().to_string()
}
