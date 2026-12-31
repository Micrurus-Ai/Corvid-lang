//! One input of an action, on the starter's form: the control a person
//! fills in, and the TypeScript that makes the action's value from its text.
//!
//! `CorvidAgentForm` gives every value as text. What the text becomes is
//! written in the starter's page, so an input whose type changed fails to
//! compile there. Only a value written as JSON is not checked that way:
//! the server checks it.

use crate::app_contract::ApplicationContract;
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

/// The input called `key` of type `ty`, or `None` for one that holds a
/// file: an action's input is sent as JSON, which has no file.
pub(crate) fn form_input(key: &str, ty: &str, label: Option<&str>, contract: &ApplicationContract) -> Option<FormInput> {
    let ty = TypeName::parse(ty);
    if holds_a_file(&ty, contract, &mut Vec::new()) {
        return None;
    }
    let read = read_property("v", key);
    let Control { settings, value } = match ty.head.as_str() {
        "Option" => optional(ty.arg(0), &read, contract),
        _ => required(&ty, &read, contract),
    };
    let label = label.map(|label| format!(", label: {}", quote(label))).unwrap_or_default();
    Some(FormInput { field: format!("{{ name: {}{label}{settings} }}", quote(key)), value })
}

fn required(ty: &TypeName, read: &str, contract: &ApplicationContract) -> Control {
    if ty.head == "Bool" {
        return Control { settings: ", type: \"checkbox\"".into(), value: format!("{read} === \"true\"") };
    }
    let mut control = plain(ty, read, contract);
    // Empty text is a `String`, and nothing else a person can mean.
    if !control.settings.is_empty() {
        control.settings.push_str(", required: true");
    }
    control
}

/// An `Option`: left empty, it is `None`. A `Bool` that may be left out has
/// three answers, which a checkbox does not.
fn optional(ty: &TypeName, read: &str, contract: &ApplicationContract) -> Control {
    let Control { settings, value } = match ty.head.as_str() {
        "Bool" => Control { settings: ", options: [\"true\", \"false\"]".into(), value: format!("{read} === \"true\"") },
        _ => plain(ty, read, contract),
    };
    Control { settings, value: format!("{read} === \"\" ? null : {value}") }
}

fn plain(ty: &TypeName, read: &str, contract: &ApplicationContract) -> Control {
    let head = ty.head.as_str();
    if head == "String" || head == "TraceId" || corvid_public_json::text_scalar::is_name(head) {
        return Control { settings: String::new(), value: read.to_string() };
    }
    if head == "Int" || head == "Float" {
        // A number box takes whole numbers alone unless it is told.
        let step = if head == "Float" { ", step: \"any\"" } else { "" };
        return Control { settings: format!(", type: \"number\"{step}"), value: format!("Number({read})") };
    }
    if let Some(cases) = cases(ty, contract) {
        return Control { settings: format!(", options: [{}]", cases.join(", ")), value: format!("{{ variant: {read} as {} }}", cases.join(" | ")) };
    }
    Control { settings: format!(", type: \"json\", placeholder: {}", quote(&format!("JSON for {ty}"))), value: format!("JSON.parse({read})") }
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
        let written = |ty: &str| form_input("x", ty, None, &contract).map(|input| (input.field, input.value));
        let is = |ty: &str, field: &str, value: &str| assert_eq!(written(ty), Some((field.into(), value.into())), "{ty}");
        is("String", r#"{ name: "x" }"#, "v.x");
        is("Decimal", r#"{ name: "x" }"#, "v.x");
        is("Int", r#"{ name: "x", type: "number", required: true }"#, "Number(v.x)");
        is("Float", r#"{ name: "x", type: "number", step: "any", required: true }"#, "Number(v.x)");
        is("Bool", r#"{ name: "x", type: "checkbox" }"#, r#"v.x === "true""#);
        is("Size", r#"{ name: "x", options: ["Small", "Large"], required: true }"#, r#"{ variant: v.x as "Small" | "Large" }"#);
        is("List<Int>", r#"{ name: "x", type: "json", placeholder: "JSON for List<Int>", required: true }"#, "JSON.parse(v.x)");
        is("Tag", r#"{ name: "x", type: "json", placeholder: "JSON for Tag", required: true }"#, "JSON.parse(v.x)");
        is("Option<String>", r#"{ name: "x" }"#, r#"v.x === "" ? null : v.x"#);
        is("Option<Int>", r#"{ name: "x", type: "number" }"#, r#"v.x === "" ? null : Number(v.x)"#);
        is("Option<Bool>", r#"{ name: "x", options: ["true", "false"] }"#, r#"v.x === "" ? null : v.x === "true""#);
        assert_eq!((written("Sheet"), written("List<Sheet>")), (None, None), "JSON has no file");
        assert_eq!(form_input("first-visit", "Int", Some("Visits"), &contract).unwrap().field, r#"{ name: "first-visit", label: "Visits", type: "number", required: true }"#);
    }
}
