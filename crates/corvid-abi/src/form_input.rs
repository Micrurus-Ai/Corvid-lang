//! One input of an action, on the starter's form: the control a person
//! fills in, and the TypeScript that makes the action's value from its text.
//!
//! `CorvidAgentForm` gives every value as text. What the text becomes is
//! written in the starter's page, so an input whose type changed fails to
//! compile there. Only a value written as JSON is not checked that way:
//! the server checks it.
//!
//! The control holds the rule its input declares, and says the server's
//! own sentence for it, as the forms Corvid draws do
//! (`corvid_runtime::browser_forms`): the pattern and the words come from
//! the same functions. A rule on a value written as JSON, and one of the
//! program's own, is the server's to hold.

use corvid_ast::{Measured, Refinement};
use corvid_public_json::refusal_words::{Kind, Why};
use corvid_public_json::text_scalar;

use crate::app_contract::{ApplicationContract, ContractBounds};
use crate::sdk_gen::TypeName;
use crate::ts_names::{quote, read_property};

/// An input's control, as `CorvidAgentForm`'s field, and its value.
pub(crate) struct FormInput {
    pub(crate) field: String,
    pub(crate) value: String,
}

/// The control's own settings, and the value made from the text `read`.
struct Control {
    settings: String,
    value: String,
}

/// The largest whole number a page holds exactly, 2^53 - 1. The box takes
/// none past it, on either side: the page would send another number.
const LARGEST_EXACT: i64 = 9_007_199_254_740_991;

/// The input called `key` of type `ty`, held to `bounds`, or `None` for one that holds a
/// file: an action's input is sent as JSON, which has no file.
pub(crate) fn form_input(key: &str, ty: &str, label: Option<&str>, bounds: &ContractBounds, contract: &ApplicationContract) -> Option<FormInput> {
    let ty = TypeName::parse(ty);
    if holds_a_file(&ty, contract, &mut Vec::new()) {
        return None;
    }
    let read = read_property("v", key);
    let rule = bounds.rule();
    let Control { settings, value } = match ty.head.as_str() {
        "Option" => optional(ty.arg(0), &read, rule.as_ref(), contract),
        _ => required(&ty, &read, rule.as_ref(), contract),
    };
    let label = label.map(|label| format!(", label: {}", quote(label))).unwrap_or_default();
    Some(FormInput { field: format!("{{ name: {}{label}{settings} }}", quote(key)), value })
}

fn required(ty: &TypeName, read: &str, rule: Option<&Refinement>, contract: &ApplicationContract) -> Control {
    if ty.head == "Bool" {
        return Control { settings: ", type: \"checkbox\"".into(), value: format!("{read} === \"true\"") };
    }
    let mut control = plain(ty, read, rule, contract);
    // Empty text is a `String`, and `Bytes` of none, unless a rule refuses
    // it. It is no other value, so any other box must be filled in.
    let may_be_empty = matches!(ty.head.as_str(), "String" | "Bytes");
    if !may_be_empty || rule.is_some_and(refuses_empty_text) {
        control.settings.push_str(", required: true");
    }
    control
}

fn refuses_empty_text(rule: &Refinement) -> bool {
    rule.refuses_blank() || rule.length_bounds().is_some_and(|(min, _)| min > 0)
}

/// An `Option`: left empty, it is `None`. A `Bool` that may be left out has
/// three answers, which a checkbox does not.
fn optional(ty: &TypeName, read: &str, rule: Option<&Refinement>, contract: &ApplicationContract) -> Control {
    let Control { settings, value } = match ty.head.as_str() {
        "Bool" => Control { settings: ", options: [\"true\", \"false\"]".into(), value: format!("{read} === \"true\"") },
        _ => plain(ty, read, rule, contract),
    };
    Control { settings, value: format!("{read} === \"\" ? null : {value}") }
}

fn plain(ty: &TypeName, read: &str, rule: Option<&Refinement>, contract: &ApplicationContract) -> Control {
    let head = ty.head.as_str();
    if head == "String" || head == "TraceId" || text_scalar::is_name(head) {
        let settings = match head {
            "String" => text_rule(rule),
            "Decimal" => amount(rule),
            // Written with its offset, so the page never guesses a time zone.
            "Instant" => ", placeholder: \"2026-01-31T09:30:00Z\"".to_string(),
            _ => String::new(),
        };
        return Control { settings, value: read.to_string() };
    }
    if head == "Int" || head == "Float" {
        return Control { settings: number(head == "Int", rule), value: format!("Number({read})") };
    }
    if let Some(cases) = cases(ty, contract) {
        return Control { settings: format!(", options: [{}]", cases.join(", ")), value: format!("{{ variant: {read} as {} }}", cases.join(" | ")) };
    }
    Control { settings: format!(", type: \"json\", placeholder: {}", quote(&format!("JSON for {ty}"))), value: format!("JSON.parse({read})") }
}

/// A text's rule, as the pattern its whole text must match.
fn text_rule(rule: Option<&Refinement>) -> String {
    let Some((rule, pattern)) = rule.and_then(|rule| Some((rule, corvid_public_json::text_pattern::text_pattern(rule)?))) else { return String::new() };
    format!(", pattern: {}{}", quote(&pattern), refused(rule, Measured::Characters))
}

/// An amount is exact text, which a number box may rewrite. Its places are
/// part of the pattern. Its range is the server's to hold: a browser
/// compares no text with a number.
fn amount(rule: Option<&Refinement>) -> String {
    let places = rule.and_then(Refinement::decimal_places);
    // One sentence for text that does not match: the rule's where its
    // places are what the pattern holds, or else what an amount is.
    let said = match rule.filter(|_| places.is_some()) {
        Some(rule) => refused(rule, Measured::Number),
        None => said("refused", &Why::NotA(Kind::Amount).in_a_place_held_to(rule)),
    };
    format!(", inputMode: \"decimal\", pattern: {}{said}", quote(&text_scalar::decimal_pattern(places)))
}

fn number(whole: bool, rule: Option<&Refinement>) -> String {
    let unreadable = said("unreadable", &Why::NotA(if whole { Kind::WholeNumber } else { Kind::Number }));
    if !whole {
        // A number box takes whole numbers alone unless it is told.
        let range = rule.and_then(Refinement::int_bounds).zip(rule);
        let range = range.map(|((min, max), rule)| format!(", min: {min}, max: {max}{}", refused(rule, Measured::Number))).unwrap_or_default();
        return format!(", type: \"number\", step: \"any\"{range}{unreadable}");
    }
    let (least, most) = rule.and_then(Refinement::int_bounds).unwrap_or((i64::MIN, i64::MAX));
    let (min, max) = (least.max(-LARGEST_EXACT), most.min(LARGEST_EXACT));
    let refused = match rule {
        Some(rule) if (min, max) == (least, most) => refused(rule, Measured::Number),
        // The page's own limit, so not in the words of a rule.
        _ => refused(&Refinement::Between { min, max, message: None }, Measured::Number),
    };
    format!(", type: \"number\", min: {min}, max: {max}{refused}{unreadable}")
}

/// The sentence for a value `rule` refuses, the server's own.
fn refused(rule: &Refinement, measured: Measured) -> String {
    said("refused", &corvid_public_json::why_a_rule_refuses(rule, measured))
}

fn said(name: &str, why: &Why) -> String {
    format!(", {name}: {}", quote(&why.message()))
}

/// The cases of a choice that holds nothing else, each as a literal.
fn cases(ty: &TypeName, contract: &ApplicationContract) -> Option<Vec<String>> {
    let declared = contract.types.iter().find(|declared| ty.args.is_empty() && declared.name == ty.head)?;
    let plain = !declared.variants.is_empty() && declared.variants.iter().all(|case| case.fields.is_empty());
    plain.then(|| declared.variants.iter().map(|case| quote(&case.name)).collect())
}

fn holds_a_file(ty: &TypeName, contract: &ApplicationContract, seen: &mut Vec<String>) -> bool {
    if ty.head == "Upload" || ty.args.iter().any(|arg| holds_a_file(arg, contract, seen)) {
        return true;
    }
    if seen.contains(&ty.head) {
        return false;
    }
    seen.push(ty.head.clone());
    let Some(declared) = contract.types.iter().find(|declared| declared.name == ty.head) else { return false };
    let fields = declared.fields.iter().chain(declared.variants.iter().flat_map(|case| &case.fields));
    fields.into_iter().any(|field| field.upload.is_some() || holds_a_file(&TypeName::parse(&field.type_name), contract, seen))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdk_gen::tests::contract_for;

    #[test]
    fn each_type_has_its_control_and_its_value() {
        let contract = contract_for(
            "public choice Size:\n    Small\n    Large\n\npublic type Tag:\n    label: String\n\npublic type Sheet:\n    @upload(max_bytes: 32, mime: \"text/csv\")\n    rows: Upload<Csv>\n",
        );
        let none = ContractBounds::default();
        let written = |ty: &str| form_input("x", ty, None, &none, &contract).map(|input| (input.field, input.value));
        let is = |ty: &str, field: &str, value: &str| assert_eq!(written(ty), Some((field.into(), value.into())), "{ty}");
        is("String", r#"{ name: "x" }"#, "v.x");
        is("Bytes", r#"{ name: "x" }"#, "v.x");
        is("Decimal", r#"{ name: "x", inputMode: "decimal", pattern: "[+\\-]?[0-9]+(\\.[0-9]+)?", refused: "Write an amount such as 12.50.", required: true }"#, "v.x");
        is("Instant", r#"{ name: "x", placeholder: "2026-01-31T09:30:00Z", required: true }"#, "v.x");
        is("Currency", r#"{ name: "x", required: true }"#, "v.x");
        // No whole number that the page would change is let through.
        let whole = r#"type: "number", min: -9007199254740991, max: 9007199254740991, refused: "Write a number between -9007199254740991 and 9007199254740991.", unreadable: "Write a whole number.""#;
        is("Int", &format!(r#"{{ name: "x", {whole}, required: true }}"#), "Number(v.x)");
        is("Float", r#"{ name: "x", type: "number", step: "any", unreadable: "Write a number.", required: true }"#, "Number(v.x)");
        is("Bool", r#"{ name: "x", type: "checkbox" }"#, r#"v.x === "true""#);
        is("Size", r#"{ name: "x", options: ["Small", "Large"], required: true }"#, r#"{ variant: v.x as "Small" | "Large" }"#);
        is("List<Int>", r#"{ name: "x", type: "json", placeholder: "JSON for List<Int>", required: true }"#, "JSON.parse(v.x)");
        is("Tag", r#"{ name: "x", type: "json", placeholder: "JSON for Tag", required: true }"#, "JSON.parse(v.x)");
        is("Option<String>", r#"{ name: "x" }"#, r#"v.x === "" ? null : v.x"#);
        is("Option<Decimal>", r#"{ name: "x", inputMode: "decimal", pattern: "[+\\-]?[0-9]+(\\.[0-9]+)?", refused: "Write an amount such as 12.50." }"#, r#"v.x === "" ? null : v.x"#);
        is("Option<Int>", &format!(r#"{{ name: "x", {whole} }}"#), r#"v.x === "" ? null : Number(v.x)"#);
        is("Option<Bool>", r#"{ name: "x", options: ["true", "false"] }"#, r#"v.x === "" ? null : v.x === "true""#);
        assert_eq!((written("Sheet"), written("List<Sheet>")), (None, None), "JSON has no file");
        assert_eq!(form_input("first-visit", "Currency", Some("Visits"), &none, &contract).unwrap().field, r#"{ name: "first-visit", label: "Visits", required: true }"#);
    }

    /// A box holds its input's rule, and says the sentence the server says.
    #[test]
    fn a_box_holds_the_rule_its_input_declares() {
        let contract = contract_for("action none() -> Int requires anyone:\n    return 1\n");
        let is = |ty: &str, rule: Refinement, settings: &str| {
            let input = form_input("x", ty, None, &ContractBounds::of(Some(&rule), ty), &contract).unwrap();
            assert_eq!(input.field, format!(r#"{{ name: "x", {settings} }}"#), "{ty}");
        };
        let short = || Refinement::LenBetween { min: 2, max: 5, message: None };
        let short_text = r#"pattern: "[\\s\\S]{2,5}", refused: "Write text of 2 to 5 characters.""#;
        is("String", short(), &format!("{short_text}, required: true"));
        is("Option<String>", short(), short_text);
        is("String", Refinement::LenBetween { min: 0, max: 5, message: None }, r#"pattern: "[\\s\\S]{0,5}", refused: "Write text of at most 5 characters.""#);
        is("String", Refinement::NotBlank { length: None, message: Some("Say who it is for".into()) }, r#"pattern: "[\\s\\S]*\\S[\\s\\S]*", refused: "Say who it is for", required: true"#);
        is("Int", Refinement::Between { min: 1, max: 9, message: None }, r#"type: "number", min: 1, max: 9, refused: "Write a number between 1 and 9.", unreadable: "Write a whole number.", required: true"#);
        // A range past what a page holds is held to what it does, and the
        // author's words, which speak of the rule, are not said for it.
        is("Int", Refinement::Between { min: 0, max: i64::MAX, message: Some("At least none".into()) }, r#"type: "number", min: 0, max: 9007199254740991, refused: "Write a number between 0 and 9007199254740991.", unreadable: "Write a whole number.", required: true"#);
        is("Decimal", Refinement::AtMostPlaces { places: 2, range: None, message: None }, r#"inputMode: "decimal", pattern: "[+\\-]?[0-9]+(\\.[0-9]{1,2})?", refused: "Write an amount with at most 2 decimal places.", required: true"#);
    }
}
