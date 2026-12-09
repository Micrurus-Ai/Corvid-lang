//! `Uncertain<T>` as JSON (confidence on values CV-6a): a record field
//! and a route's response declared `Uncertain<T>` are written as
//! `{"value": T, "confidence": 0.62}`, and the application contract,
//! OpenAPI and every client describe that one shape from the one
//! declaration.

use corvid_driver::compile_to_ir_with_config_at_path;

const TRIAGE: &str = "\
public type Triage:
    ticket: String
    priority: Uncertain<String>

prompt classify(ticket: String) -> String:
    \"\"\"Classify {ticket}\"\"\"

public agent triage(ticket: String) -> Triage:
    return Triage(ticket, classify(ticket))

agent main() -> Int:
    return 1
";

fn errors(main: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, main).unwrap();
    match compile_to_ir_with_config_at_path(main, &file, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

#[test]
fn every_client_sees_the_value_and_its_confidence() {
    assert_eq!(errors(TRIAGE), Vec::<String>::new());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, TRIAGE).unwrap();
    let contract = corvid_driver::compile_to_application_contract_with_config(TRIAGE, file.to_str().unwrap(), "test", None)
        .unwrap_or_else(|d| panic!("{d:#?}"));
    let triage = contract.types.iter().find(|ty| ty.name == "Triage").expect("Triage is public");
    let priority = triage.fields.iter().find(|field| field.name == "priority").expect("the field");
    assert_eq!(priority.type_name, "Uncertain<String>");

    let types = corvid_abi::ts_client::emit_ts_client(&contract)
        .expect("the TypeScript client writes it")
        .into_iter()
        .find(|file| file.filename == "types.ts")
        .unwrap()
        .contents;
    assert!(types.contains("priority: { value: string; confidence: number }"), "{types}");

    let openapi = corvid_abi::openapi::emit_openapi(&contract).to_string();
    assert!(openapi.contains(r#""required":["value","confidence"]"#), "{openapi}");
    assert!(openapi.contains(r#""confidence":{"maximum":1,"minimum":0,"type":"number"}"#), "{openapi}");

    // The SDKs read the object and keep the value; none refuses the type.
    for language in [
        corvid_abi::sdk_gen::SdkLanguage::Python,
        corvid_abi::sdk_gen::SdkLanguage::Swift,
        corvid_abi::sdk_gen::SdkLanguage::Kotlin,
    ] {
        let sdk: String = corvid_abi::sdk_gen::emit_sdk(&contract, language)
            .unwrap_or_else(|e| panic!("{language:?}: {e}"))
            .into_iter()
            .map(|file| file.contents)
            .collect();
        assert!(sdk.contains("priority"), "{language:?}: {sdk}");
    }
}

/// A route's response and body may say it (CV-6b); its path and query
/// are text in a URL and cannot, and a tool's signature still waits.
#[test]
fn a_response_and_a_body_may_say_uncertain_and_a_url_may_not() {
    let response = "\
prompt classify(ticket: String) -> String:
    \"\"\"Classify {ticket}\"\"\"

traces: none

server desk:
    route GET \"/priority\" -> json Uncertain<String>:
        return classify(\"the ticket\")
";
    assert_eq!(errors(response), Vec::<String>::new());

    let body = "\
type Guess:
    text: String

traces: none

server desk:
    route POST \"/guess\" body Uncertain<String> -> json Guess:
        return Guess(\"x\")
";
    assert_eq!(errors(body), Vec::<String>::new());

    let query = "\
type Search:
    text: Uncertain<String>

type Guess:
    text: String

traces: none

server desk:
    route GET \"/guess\" query Search -> json Guess:
        return Guess(\"x\")
";
    let found = errors(query);
    // The query-string rule refuses it first, by the field's name.
    assert!(found.iter().any(|e| e.starts_with("[E0725]") && e.contains("a query string cannot carry")), "{found:#?}");
}

/// An action's result says it too (CV-6b): the contract names the type
/// the server answers with, so the TypeScript caller is typed to the pair
/// the server sends.
#[test]
fn an_actions_result_is_described_as_the_pair_it_answers() {
    let source = "\
prompt classify(ticket: String) -> String:
    \"\"\"Classify {ticket}\"\"\"

action priority(ticket: String) -> Uncertain<String> requires anyone:
    return classify(ticket)
";
    assert_eq!(errors(source), Vec::<String>::new());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, source).unwrap();
    let contract = corvid_driver::compile_to_application_contract_with_config(source, file.to_str().unwrap(), "test", None)
        .unwrap_or_else(|d| panic!("{d:#?}"));
    let openapi = corvid_abi::openapi::emit_openapi(&contract).to_string();
    assert!(openapi.contains(r#""required":["value","confidence"]"#), "{openapi}");
    let client: String = corvid_abi::ts_client::emit_ts_client(&contract)
        .expect("the TypeScript client writes it")
        .into_iter()
        .map(|file| file.contents)
        .collect();
    assert!(client.contains("{ value: string; confidence: number }"), "{client}");
}

/// An action's result says it too (CV-6b): the contract names the type
/// the server answers with, so the TypeScript caller is typed to the pair
/// the server sends.
#[test]
fn an_actions_result_is_described_as_the_pair_it_answers() {
    let source = "\
prompt classify(ticket: String) -> String:
    \"\"\"Classify {ticket}\"\"\"

action priority(ticket: String) -> Uncertain<String> requires anyone:
    return classify(ticket)
";
    assert_eq!(errors(source), Vec::<String>::new());
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("main.cor");
    std::fs::write(&file, source).unwrap();
    let contract = corvid_driver::compile_to_application_contract_with_config(source, file.to_str().unwrap(), "test", None)
        .unwrap_or_else(|d| panic!("{d:#?}"));
    let openapi = corvid_abi::openapi::emit_openapi(&contract).to_string();
    assert!(openapi.contains(r#""required":["value","confidence"]"#), "{openapi}");
    let client: String = corvid_abi::ts_client::emit_ts_client(&contract)
        .expect("the TypeScript client writes it")
        .into_iter()
        .map(|file| file.contents)
        .collect();
    assert!(client.contains("{ value: string; confidence: number }"), "{client}");
}
