//! B43 SH-1a: one list of what a program needs from its environment,
//! read from the program and every module it imports.

use corvid_driver::{program_requirements, NeededWhen, VariableReader};

const MAIN: &str = r#"import "std:secrets" use secret
import "./billing" as billing

identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")

type PaymentEvent:
    id: String

traces:
    location: env("NOTES_TRACE_DIR")
    keep: 720 hours

server payments:
    route POST "/webhooks/stripe" body PaymentEvent verified stripe(secret: "STRIPE_WEBHOOK_SECRET", within: 5 minutes) -> json String:
        return body.id

agent has_support_key() -> Bool:
    return secret("SUPPORT_API_KEY").is_ok()

agent has_named_key(name: String) -> Bool:
    return secret(name).is_ok()
"#;

const BILLING: &str = r#"database billing:
    engine: postgres
    location: env("BILLING_DATABASE_URL")
    tls: disabled
    connections: 4
    encryption: key(secret("BILLING_DATA_KEY"))

table Customer:
    key id: Int
    stripe_key: Secret
"#;

fn requirements() -> corvid_driver::ProgramRequirements {
    let dir = tempfile::tempdir().expect("temp dir");
    let main = dir.path().join("main.cor");
    std::fs::write(&main, MAIN).unwrap();
    std::fs::write(dir.path().join("billing.cor"), BILLING).unwrap();
    program_requirements(MAIN, &main).unwrap_or_else(|diags| panic!("{diags:#?}"))
}

fn when_of(requirements: &corvid_driver::ProgramRequirements, name: &str) -> NeededWhen {
    requirements
        .variables
        .iter()
        .find(|v| v.name == name)
        .unwrap_or_else(|| panic!("`{name}` missing from {:#?}", requirements.variables))
        .when
}

#[test]
fn every_source_of_a_needed_variable_is_listed_once_with_its_reader() {
    let found = requirements();
    let names: Vec<&str> = found.variables.iter().map(|v| v.name.as_str()).collect();
    for expected in [
        "STRIPE_WEBHOOK_SECRET",
        "NOTES_TRACE_DIR",
        "CORVID_OAUTH_GOOGLE_CLIENT_ID",
        "CORVID_OAUTH_GOOGLE_CLIENT_SECRET",
        "BILLING_DATA_KEY",
        "BILLING_DATABASE_URL",
        "SUPPORT_API_KEY",
    ] {
        assert_eq!(names.iter().filter(|n| **n == expected).count(), 1, "{expected} in {names:?}");
    }
    let webhook = found.variables.iter().find(|v| v.name == "STRIPE_WEBHOOK_SECRET").unwrap();
    assert_eq!(webhook.reader, VariableReader::Webhook { route: "POST /webhooks/stripe".into() });
    assert_eq!(found.identity_providers, vec!["google".to_string()]);
}

#[test]
fn each_variable_says_when_its_absence_is_noticed() {
    let found = requirements();
    for start in ["STRIPE_WEBHOOK_SECRET", "NOTES_TRACE_DIR", "CORVID_OAUTH_GOOGLE_CLIENT_SECRET", "BILLING_DATA_KEY"] {
        assert_eq!(when_of(&found, start), NeededWhen::AtStart, "{start}");
    }
    assert_eq!(when_of(&found, "BILLING_DATABASE_URL"), NeededWhen::AtFirstUse);
    assert_eq!(when_of(&found, "SUPPORT_API_KEY"), NeededWhen::AtCall);
}

/// The encryption key of a database declared in an imported module is a
/// start-time need, as the root module's are.
#[test]
fn an_imported_modules_encryption_key_is_needed_at_start() {
    let found = requirements();
    let key = found.variables.iter().find(|v| v.name == "BILLING_DATA_KEY").unwrap();
    assert_eq!(key.reader, VariableReader::DatabaseEncryption { database: "billing".into() });
    assert!(found.needed_at_start().any(|v| v.name == "BILLING_DATA_KEY"));
}

/// A secret whose name is computed at run time cannot be listed, so the
/// agent that reads it is named instead.
#[test]
fn a_computed_secret_name_is_reported_by_agent() {
    let found = requirements();
    assert_eq!(found.computed_secret_names, vec!["has_named_key".to_string()]);
}

fn requirements_of(source: &str) -> corvid_driver::ProgramRequirements {
    let dir = tempfile::tempdir().expect("temp dir");
    let main = dir.path().join("main.cor");
    std::fs::write(&main, source).unwrap();
    program_requirements(source, &main).unwrap_or_else(|diags| panic!("{diags:#?}"))
}

const MODELS: &str = "model fast:\n    provider: openai\n    name: \"gpt-4o-mini\"\n\n\
                      model careful:\n    provider: gemini\n    name: \"gemini-2.0-flash\"\n\n\
                      model nearby:\n    provider: ollama\n    name: \"llama3\"\n\n\
                      prompt brief(notes: String) -> String:\n    route:\n        _ -> fast\n    \"Summarize: {notes}\"\n\n";

/// A declared model names its provider, so a deploy knows the key it needs
/// before the app runs (SH-1d): one variable per hosted model, the one the
/// runtime reads first, noticed at the first model call. A provider that
/// needs no key adds nothing.
#[test]
fn a_declared_models_provider_key_is_needed_at_first_use() {
    let found = requirements_of(&format!("{MODELS}agent main() -> String:\n    return brief(\"milk\")\n"));
    let keys: Vec<(String, String, NeededWhen)> = found
        .variables
        .iter()
        .filter(|v| matches!(v.reader, VariableReader::ModelProviderKey { .. }))
        .map(|v| (v.name.clone(), v.reader.to_string(), v.when))
        .collect();
    assert_eq!(
        keys,
        vec![
            ("GOOGLE_API_KEY".to_string(), "model `careful`'s Gemini key".to_string(), NeededWhen::AtFirstUse),
            ("OPENAI_API_KEY".to_string(), "model `fast`'s OpenAI key".to_string(), NeededWhen::AtFirstUse),
        ]
    );
}

/// A program that calls no model needs no model's key, whatever it declares.
#[test]
fn a_program_that_calls_no_model_needs_no_model_key() {
    let found = requirements_of(&format!("{MODELS}agent main() -> Int:\n    return 1\n"));
    assert!(
        !found.variables.iter().any(|v| matches!(v.reader, VariableReader::ModelProviderKey { .. })),
        "{:#?}",
        found.variables
    );
}

/// An `embed()` call uses its model's provider as a prompt does, so a
/// program whose only model use is embedding needs that model's key too.
#[test]
fn a_program_that_only_embeds_needs_its_models_key() {
    let source = "effect embedding_call:\n    cost: $0.00002\n\n\
                  model text_small:\n    provider: openai\n    name: \"text-embedding-3-small\"\n    embeds: 3\n    effects: embedding_call\n\n\
                  agent main() -> List<Float>:\n    return text_small.embed(\"milk\").values()\n";
    let found = requirements_of(source);
    assert!(found.calls_models, "an embed() call is a model call");
    let keys: Vec<(&str, String)> = found
        .variables
        .iter()
        .filter(|v| matches!(v.reader, VariableReader::ModelProviderKey { .. }))
        .map(|v| (v.name.as_str(), v.reader.to_string()))
        .collect();
    assert_eq!(keys, vec![("OPENAI_API_KEY", "model `text_small`'s OpenAI key".to_string())]);
}
