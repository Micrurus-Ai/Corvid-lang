//! `@budget` is checked while compiling against every model a call can be
//! charged at: the one it is sent to, those a failed call moves to
//! (`fall_back_to` in the project's `corvid.toml`), at the prices that file
//! gives, and those an imported module declares.

use corvid_driver::{compile_checked_at_path, compile_to_application_contract_and_plan, load_corvid_config_for, CompileResult};
use std::path::PathBuf;

const PROGRAM: &str = r#"model small:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5
    max_tokens: 200

prompt shorten(text: String where len_between(1, 100)) -> String:
    route:
        _ -> small
    "Shorten: {text}"

public @budget(BUDGET)
agent brief(text: String where len_between(1, 100)) -> String:
    return shorten(text)

agent main() -> String:
    return "ready"
"#;

/// 691 tokens in and 200 out, at $1 and $5 a million.
const AT_SMALL: &str = "$0.001691";
/// The same call at $3 and $15.
const AT_LARGE: &str = "$0.005073";

const MOVES_TO_LARGE: &str = r#"[llm.models.small]
fall_back_to = ["large"]

[llm.models.large]
provider = "anthropic"
input_cost_per_million = "$3"
output_cost_per_million = "$15"
"#;

struct Project {
    _dir: tempfile::TempDir,
    path: PathBuf,
}

fn project(source: &str, corvid_toml: &str) -> Project {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.cor");
    std::fs::write(&path, source).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), corvid_toml).unwrap();
    Project { _dir: dir, path }
}

fn checked(source: &str, corvid_toml: &str) -> CompileResult {
    let project = project(source, corvid_toml);
    compile_checked_at_path(source, &project.path, load_corvid_config_for(&project.path).as_ref()).0
}

fn passes(source: &str, corvid_toml: &str) {
    let result = checked(source, corvid_toml);
    assert!(result.ok(), "{:#?}", result.diagnostics);
    assert!(result.warnings.iter().all(|warning| warning.code != "W0252"), "{:#?}", result.warnings);
}

fn refused(source: &str, corvid_toml: &str) -> String {
    let result = checked(source, corvid_toml);
    assert_eq!(result.diagnostics.len(), 1, "{:#?}", result.diagnostics);
    result.diagnostics[0].message.clone()
}

fn unchecked(source: &str, corvid_toml: &str) -> String {
    let result = checked(source, corvid_toml);
    assert!(result.ok(), "{:#?}", result.diagnostics);
    result.warnings.into_iter().find(|warning| warning.code == "W0252").expect("the budget is not checked").message
}

fn with_budget(budget: &str) -> String {
    PROGRAM.replace("BUDGET", budget)
}

#[test]
fn a_budget_covers_the_model_a_failed_call_moves_to() {
    passes(&with_budget(AT_SMALL), "");
    let said = refused(&with_budget("$0.005"), MOVES_TO_LARGE);
    assert!(said.contains(AT_LARGE) && said.contains("`corvid.toml`") && said.contains("`fall_back_to`"), "{said}");
    passes(&with_budget(AT_LARGE), MOVES_TO_LARGE);
}

/// The project's `corvid.toml` prices a call as it will when the program
/// runs, over the price the model declares.
#[test]
fn a_budget_is_checked_at_the_price_corvid_toml_gives() {
    let dearer = "[llm.models.small]\ninput_cost_per_million = \"$3\"\noutput_cost_per_million = \"$15\"\n";
    assert!(refused(&with_budget(AT_SMALL), dearer).contains(AT_LARGE));
    passes(&with_budget(AT_LARGE), dearer);
}

#[test]
fn a_fallback_with_no_price_leaves_the_budget_unchecked_and_is_named() {
    let unpriced = "[llm.models.small]\nfall_back_to = [\"large\"]\n\n[llm.models.large]\nprovider = \"anthropic\"\n";
    let said = unchecked(&with_budget("$0.05"), unpriced);
    assert!(said.contains("Model large has no price, and a failed call to small moves to it (`fall_back_to`)"), "{said}");
}

/// A `corvid.toml` no run can start with leaves the budget unchecked, and
/// the warning says what is wrong with the file.
#[test]
fn a_model_table_that_cannot_be_read_is_said() {
    let said = unchecked(&with_budget("$0.05"), "[llm.models.small]\nfall_back_to = [\"nowhere\"]\n");
    assert!(said.contains("configuration cannot be read") && said.contains("falls back to `nowhere`"), "{said}");
}

/// The contract a build writes says what its bound was worked out from: the
/// models a call can move to, and whose prices they are. The plan a server
/// prices again when it starts holds the source's prices alone.
#[test]
fn the_contract_names_the_models_its_bound_covers() {
    let source = with_budget("$1.00");
    let project = project(&source, MOVES_TO_LARGE);
    let config = load_corvid_config_for(&project.path);
    let (contract, plan) = compile_to_application_contract_and_plan(&source, project.path.to_str().unwrap(), "", config.as_ref()).unwrap_or_else(|d| panic!("{d:#?}"));
    let contract = serde_json::to_value(&contract).unwrap();
    let models = contract["models"].as_array().unwrap();
    assert_eq!(models.len(), 2, "{models:#?}");
    assert_eq!((&models[0]["name"], &models[0]["priced_by"]), (&"large".into(), &"configured".into()));
    assert_eq!((&models[1]["name"], &models[1]["priced_by"], &models[1]["fall_back_to"]), (&"small".into(), &"declared".into(), &serde_json::json!(["large"])));
    let brief = contract["agents"].as_array().unwrap().iter().find(|agent| agent["name"] == "brief").unwrap();
    let usd = |text: &str| corvid_types::effects::amount::Decimal::parse(text.trim_start_matches('$')).unwrap();
    assert_eq!(usd(brief["capabilities"]["cost"]["bound_usd"].as_str().unwrap()), usd(AT_LARGE));
    assert_eq!(usd(&plan.pricing.bound_plan(&plan.costs["brief"]).bound_usd.expect("a bound")), usd(AT_SMALL));
}

/// A model an imported module declares keeps its price, as it keeps its
/// `max_tokens`: both are read from the one declaration.
#[test]
fn an_imported_models_price_and_limit_are_both_counted() {
    let module = PROGRAM.split("public @budget").next().unwrap().replace("prompt shorten", "public prompt shorten");
    let program = |budget: &str| {
        format!("import \"./models.cor\" use shorten\n\n@budget({budget})\nagent brief(text: String where len_between(1, 100)) -> String:\n    return shorten(text)\n\nagent main() -> String:\n    return \"ready\"\n")
    };
    let check = |budget: &str| {
        let source = program(budget);
        let project = project(&source, "");
        std::fs::write(project.path.with_file_name("models.cor"), &module).unwrap();
        compile_checked_at_path(&source, &project.path, None).0
    };
    let enough = check(AT_SMALL);
    assert!(enough.ok() && enough.warnings.iter().all(|warning| warning.code != "W0252"), "{:#?} {:#?}", enough.diagnostics, enough.warnings);
    let short = check("$0.00169");
    assert_eq!(short.diagnostics.len(), 1, "{:#?}", short.diagnostics);
    assert!(short.diagnostics[0].message.contains(AT_SMALL), "{}", short.diagnostics[0].message);
}

/// Two files may each have a prompt of one name, asked for different types:
/// the bound counts the larger schema, never the smaller for both.
#[test]
fn prompts_of_one_name_never_share_the_smaller_schema() {
    let model = "model small:\n    input_cost_per_million: $1\n    output_cost_per_million: $5\n    max_tokens: 200\n\n";
    let program = |import: &str, call: &str| {
        format!("{import}{model}type Wide:\n    a_long_field_name: Bool\n    another_long_field_name: Bool\n    a_third_long_field_name: Bool\n\nprompt judge() -> Wide:\n    route:\n        _ -> small\n    \"Judge.\"\n\npublic agent main() -> Bool:\n    {call}\n    return judge().a_long_field_name\n")
    };
    let module = format!("{model}type Narrow:\n    ok: Bool\n\nprompt judge() -> Narrow:\n    route:\n        _ -> small\n    \"Judge.\"\n\npublic agent narrow() -> Bool:\n    return judge().ok\n");
    let bound = |source: &str| {
        let project = project(source, "");
        std::fs::write(project.path.with_file_name("other.cor"), &module).unwrap();
        let (contract, _) = compile_to_application_contract_and_plan(source, project.path.to_str().unwrap(), "", None).unwrap_or_else(|d| panic!("{d:#?}"));
        let contract = serde_json::to_value(&contract).unwrap();
        let bound = contract["agents"][0]["capabilities"]["cost"]["bound_usd"].as_str().unwrap_or_else(|| panic!("{contract:#}")).to_string();
        corvid_types::effects::amount::Decimal::parse(&bound).unwrap()
    };
    let alone = bound(&program("", "unused = true"));
    let beside_the_other = bound(&program("import \"./other.cor\" use narrow\n\n", "unused = true"));
    assert_eq!(beside_the_other, alone);
}
