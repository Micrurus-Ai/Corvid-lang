//! A request's declared `timeout:` is published
//! (docs/proposals/a-request-time-limit-is-declared.md): the Application
//! Contract gives each route's and action's limit as `timeout_secs`, and
//! the OpenAPI description as `x-corvid-timeout-seconds` with the `504` a
//! request past it is answered. A request with no limit, or a server that
//! declares none, publishes neither, so its description is as before.

use corvid_abi::app_contract::{effect_decls_of, emit_application_contract, ApplicationContract, ContractOptions};
use corvid_abi::openapi::emit_openapi;
use corvid_types::effects::EffectRegistry;

fn contract(source: &str) -> ApplicationContract {
    let tokens = corvid_syntax::lex(source).expect("lex");
    let (file, errors) = corvid_syntax::parse_file(&tokens);
    assert!(errors.is_empty(), "parse: {errors:?}");
    let resolved = corvid_resolve::resolve(&file);
    let checked = corvid_types::typecheck(&file, &resolved);
    assert!(checked.errors.is_empty(), "check: {:?}", checked.errors);
    let registry = EffectRegistry::from_decls(&effect_decls_of(&file));
    emit_application_contract(
        &file,
        &resolved,
        &checked,
        &registry,
        &ContractOptions { source_path: "app.cor", compiler_version: "test", generated_at: "now", pricing: None, cost_imports: None },
    )
}

const SHOP: &str = r#"traces: none

action ping(n: Int) -> Int requires anyone:
    return n

action summarize(text: String) -> String requires anyone:
    timeout: 120s
    return text

action wait(n: Int) -> Int requires anyone:
    timeout: none
    return n

server shop:
    timeout: 30s

    route GET "/stock" -> json Int:
        return 12

    route GET "/report" -> json Int:
        timeout: 300s
        return 1

    route GET "/feed" -> json Int:
        timeout: none
        return 2
"#;

#[test]
fn each_route_and_action_publishes_the_limit_it_runs_under() {
    let contract = contract(SHOP);
    let route = |path: &str| contract.routes.iter().find(|route| route.path == path).unwrap().timeout_secs;
    let action = |name: &str| contract.actions.iter().find(|action| action.callable.name == name).unwrap().timeout_secs;
    assert_eq!((route("/stock"), route("/report"), route("/feed")), (Some(30), Some(300), None));
    assert_eq!((action("ping"), action("summarize"), action("wait")), (Some(30), Some(120), None));

    let openapi = emit_openapi(&contract);
    let stock = &openapi["paths"]["/stock"]["get"];
    assert_eq!(stock["x-corvid-timeout-seconds"], 30, "{stock}");
    assert_eq!(stock["responses"]["504"]["description"], "The request did not finish within its 30-second limit", "{stock}");
    let late = &stock["responses"]["504"]["content"]["application/json"]["schema"];
    assert_eq!(late["required"], serde_json::json!(["error", "detail"]), "{stock}");
    assert_eq!(late["properties"]["error"]["const"], "request_timeout", "{stock}");
    let summarize = &openapi["paths"]["/actions/summarize"]["post"];
    assert_eq!(summarize["x-corvid-timeout-seconds"], 120, "{summarize}");
    assert!(summarize["responses"].get("504").is_some(), "{summarize}");
    for unlimited in [&openapi["paths"]["/feed"]["get"], &openapi["paths"]["/actions/wait"]["post"]] {
        assert!(unlimited.get("x-corvid-timeout-seconds").is_none() && unlimited["responses"].get("504").is_none(), "{unlimited}");
    }
}

#[test]
fn a_server_that_declares_no_limit_publishes_none() {
    let undeclared = SHOP.replace("    timeout: 30s\n\n", "");
    let contract = contract(&undeclared);
    let stock = contract.routes.iter().find(|route| route.path == "/stock").unwrap();
    assert_eq!(stock.timeout_secs, None);
    let text = serde_json::to_string(&contract).unwrap();
    // Only the limits written on a route or an action are published.
    assert_eq!(text.matches("\"timeout_secs\"").count(), 2, "{text}");
    let openapi = emit_openapi(&contract);
    assert!(openapi["paths"]["/stock"]["get"]["responses"].get("504").is_none());
}
