//! `GET /.well-known/corvid` on both servers: `corvid serve` and the server
//! `corvid build --target server` makes serve the same Application
//! Contract. Each prices it when it starts with its runtime's prices and
//! default model (`Runtime::price_contract`), through one function
//! (`corvid_abi::contract_cost::reprice`), so an assistant reading a
//! deployed built server is told what `corvid serve` would tell it, at the
//! prices the server charges. Each says when its contract was made, which
//! is the build for a built server and the start for `corvid serve`, so
//! that one field is compared as a time and left out of the rest.

mod serve_support;

use std::path::Path;
use std::process::{Child, Command, Stdio};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

const PROGRAM: &str = r#"traces: none

model haiku:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5

model sonnet:
    provider: anthropic
    name: "claude-sonnet-4-5"
    input_cost_per_million: $3
    output_cost_per_million: $15

model terse:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5
    max_tokens: 200

prompt shorten(text: String where len_between(1, 100)) -> String:
    route:
        _ -> terse
    "Shorten: {text}"

prompt either(text: String where len_between(1, 100)) -> String:
    route:
        text == "terse" -> terse
        _ -> sonnet
    "Shorten: {text}"

prompt summarize(text: String where len_between(1, 100)) -> String:
    route:
        _ -> haiku
    with max_tokens 200
    "Summarize: {text}"

prompt draft(text: String where len_between(1, 100)) -> String:
    with max_tokens 100
    "Draft {text}"

public agent brief(text: String where len_between(1, 100)) -> String:
    return summarize(text)

public agent loose(text: String where len_between(1, 100)) -> String:
    return draft(text)

public agent limited_by_its_model(text: String where len_between(1, 100)) -> String:
    return shorten(text)

public agent one_model_has_no_limit(text: String where len_between(1, 100)) -> String:
    return either(text)

server shop:
    route GET "/health" -> json String:
        return "ok"
"#;

/// The deployment prices haiku above its declaration.
const CONFIG: &str = r#"
[llm.models.haiku]
input_cost_per_million = 2
output_cost_per_million = 8
"#;

/// Another deployment's file, where a failed call to haiku moves to sonnet
/// at the price sonnet declares.
const DEPLOYED: &str = r#"
[llm.models.haiku]
input_cost_per_million = 2
output_cost_per_million = 8
fall_back_to = ["sonnet"]

[llm.models.sonnet]
"#;

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The contract a server serves, with `generated_at` taken out after it
/// is checked to be an RFC 3339 time.
fn contract(mut command: Command, model: &str) -> serde_json::Value {
    command.env("CORVID_MODEL", model).env_remove("SOURCE_DATE_EPOCH");
    let (child, port) = serve_support::serve_on_its_own_port(command.stderr(Stdio::inherit()));
    let running = Running(child);
    let (status, headers, body) = serve_support::request(port, "GET", "/.well-known/corvid", "", &[]).expect("an answer");
    drop(running);
    assert_eq!(status, 200, "{body:#}");
    let content_type = headers.iter().find(|(name, _)| name == "content-type").map(|(_, value)| value.as_str()).unwrap_or_default();
    assert!(content_type.starts_with("application/json"), "{content_type}");
    let mut body = body;
    let made = body.as_object_mut().and_then(|fields| fields.remove("generated_at")).unwrap_or_default();
    let made = made.as_str().unwrap_or_else(|| panic!("generated_at is text: {made}"));
    OffsetDateTime::parse(made, &Rfc3339).unwrap_or_else(|error| panic!("`{made}` is not an RFC 3339 time: {error}"));
    body
}

fn corvid_serve(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_corvid"));
    command.args(["serve", "main.cor", "--listen", "127.0.0.1:0"]).env_remove("CORVID_RUNTIME_STATICLIB_OVERRIDE").current_dir(dir);
    command
}

fn bound(contract: &serde_json::Value, agent: &str) -> serde_json::Value {
    let agents = contract["agents"].as_array().expect("agents");
    let found = agents.iter().find(|a| a["name"] == agent).unwrap_or_else(|| panic!("{agent}: {contract:#}"));
    found["capabilities"]["cost"]["bound_usd"].clone()
}

#[test]
fn both_servers_serve_the_same_contract_priced_as_they_charge() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), PROGRAM).unwrap();
    std::fs::write(dir.path().join("corvid.toml"), CONFIG).unwrap();
    let built = serve_support::built_server(dir.path());
    let built_path = built.get_program().to_owned();
    let built_server = || {
        let mut command = Command::new(&built_path);
        command.env("CORVID_PORT", "0").current_dir(dir.path());
        command
    };

    for model in ["haiku", "sonnet"] {
        let from_serve = contract(corvid_serve(dir.path()), model);
        let from_built = contract(built_server(), model);
        assert_eq!(
            serde_json::to_string(&from_built).unwrap(),
            serde_json::to_string(&from_serve).unwrap(),
            "with {model} the default, the built server serves the contract corvid serve does, but for when each was made"
        );
        // The prices are the deployment's: haiku at its `corvid.toml` price.
        let haiku = from_serve["models"].as_array().unwrap().iter().find(|m| m["name"] == "haiku").cloned().unwrap();
        assert_eq!((haiku["input_per_million"].as_str(), haiku["priced_by"].as_str()), (Some("2.000000"), Some("configured")), "{haiku:#}");
        assert!(bound(&from_serve, "brief").is_string(), "{from_serve:#}");
        assert!(bound(&from_serve, "loose").is_string(), "the default model is known to a running server: {from_serve:#}");
        // The prompt sets no `max_tokens`, so its model's own 200 is sent
        // and counted: 691 tokens in at $1 a million, 200 out at $5.
        assert_eq!(bound(&from_serve, "limited_by_its_model"), "0.001691", "{from_serve:#}");
        let unbounded = from_serve["agents"].as_array().unwrap().iter().find(|a| a["name"] == "one_model_has_no_limit").unwrap();
        let cost = &unbounded["capabilities"]["cost"];
        assert!(cost["bound_usd"].is_null(), "{cost:#}");
        let reasons = cost["unknown_because"].as_array().unwrap();
        assert_eq!(reasons.len(), 1, "{reasons:#?}");
        assert_eq!(reasons[0]["kind"], "no_max_tokens");
        assert!(reasons[0]["message"].as_str().unwrap().contains("nor model sonnet,"), "{reasons:#?}");
    }

    // Each server prices the contract with the file it runs with, which
    // need not be the one the program was built with: here a failed call to
    // haiku moves to sonnet, so 693 tokens in and 200 out can cost what
    // sonnet charges, $3 and $15 a million, and not haiku's $2 and $8.
    std::fs::write(dir.path().join("deployed.toml"), DEPLOYED).unwrap();
    let deployed = |mut command: Command| {
        command.env("CORVID_CONFIG", dir.path().join("deployed.toml"));
        contract(command, "haiku")
    };
    let (from_serve, from_built) = (deployed(corvid_serve(dir.path())), deployed(built_server()));
    assert_eq!(serde_json::to_string(&from_built).unwrap(), serde_json::to_string(&from_serve).unwrap());
    let usd = |bound: serde_json::Value| corvid_types::effects::amount::Decimal::parse(bound.as_str().expect("a bound")).unwrap();
    assert_eq!(usd(bound(&from_built, "brief")).to_float(), 0.005079, "{from_built:#}");
    let haiku = from_built["models"].as_array().unwrap().iter().find(|m| m["name"] == "haiku").cloned().unwrap();
    assert_eq!(haiku["fall_back_to"], serde_json::json!(["sonnet"]), "the contract names the models its bound covers");
    assert_eq!(usd(bound(&contract(built_server(), "haiku"), "brief")).to_float(), 0.002986, "with the file beside it, no call moves");

    // A prompt that names no model is priced at the default model each
    // server starts with, so the two answers differ alike.
    let with_haiku = contract(built_server(), "haiku");
    let with_sonnet = contract(built_server(), "sonnet");
    assert_ne!(bound(&with_haiku, "loose"), bound(&with_sonnet, "loose"));
    assert_eq!(bound(&with_haiku, "brief"), bound(&with_sonnet, "brief"), "a prompt that names its model is priced the same");
}

/// A program with no routes and no actions, whose entry agent fails each
/// time it runs: a server that ran it to answer a check would not start,
/// or would not be ready.
const AN_ENTRY_PROGRAM: &str = r#"traces: none

agent main() -> Int:
    return "a run of the entry agent".length() / ("x".length() - 1)
"#;

/// The server a program with no routes and no actions is built into runs
/// its entry program for a request (`corvid serve` serves no such
/// program), and asks it, as it asks a route runner, for its contract at
/// start and whether it is ready. Neither question runs the entry agent:
/// the server starts, is ready, and serves the program's contract.
#[test]
fn a_server_with_no_routes_answers_its_checks_without_running_its_agent() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), AN_ENTRY_PROGRAM).unwrap();
    let mut built = serve_support::built_server(dir.path());
    built.env_remove("SOURCE_DATE_EPOCH");
    let (child, port) = serve_support::serve_on_its_own_port(built.stderr(Stdio::inherit()));
    let running = Running(child);
    let (ready, _, _) = serve_support::request(port, "GET", "/readyz", "", &[]).expect("an answer");
    let (status, _, contract) = serve_support::request(port, "GET", "/.well-known/corvid", "", &[]).expect("an answer");
    let (ran, _, _) = serve_support::request(port, "GET", "/", "", &[]).expect("an answer");
    drop(running);
    assert_eq!(ready, 200, "ready, without running the entry agent");
    assert_eq!(status, 200, "{contract:#}");
    assert!(contract["contract_version"].is_u64(), "the program's contract, not what its agent printed: {contract:#}");
    assert_eq!(ran, 500, "a request still runs the entry agent, which fails");
}
