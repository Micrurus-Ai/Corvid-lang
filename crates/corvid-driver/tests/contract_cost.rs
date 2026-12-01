//! The contract's cost estimate (model prices MP-4b): each action publishes
//! one upper bound on its model and tool cost as an exact decimal string,
//! or why it is not known, with the models and their prices; a served
//! contract prices with the deployment's prices.

use corvid_abi::app_contract::ApplicationContract;
use corvid_abi::contract_cost::{ModelPrices, PricedBy};
use corvid_driver::{compile_to_application_contract_priced, compile_to_application_contract_with_config};
use serde_json::{json, Value};

const SRC: &str = r#"model haiku:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5

effect paid_lookup:
    cost: $0.05

tool look_up(q: String) -> String uses paid_lookup

prompt summarize(text: String where len_between(1, 100)) -> String:
    route:
        _ -> haiku
    with max_tokens 200
    "Summarize: {text}"

prompt draft(text: String) -> String:
    "Draft {text}"

public @budget($1.00)
agent brief(text: String where len_between(1, 100)) -> String uses paid_lookup:
    found = look_up(text)
    return summarize(text)

public agent loose(text: String) -> String:
    return draft(text)
"#;

fn contract() -> ApplicationContract {
    compile_to_application_contract_with_config(SRC, "app.cor", "", None).unwrap_or_else(|d| panic!("{d:#?}"))
}

fn agent_cost(contract: &ApplicationContract, name: &str) -> Value {
    let agent = contract.agents.iter().find(|a| a.name == name).unwrap_or_else(|| panic!("agent {name}"));
    serde_json::to_value(&agent.capabilities).unwrap()
}

/// A bounded, priced action publishes its bound exactly: the model call
/// (input bytes and output tokens at the declared prices) plus the tool's
/// declared cost. Its `@budget` is a separate value.
#[test]
fn a_bounded_priced_action_publishes_an_exact_bound_and_its_budget() {
    let caps = agent_cost(&contract(), "brief");
    let input = "Summarize: ".len() as i64 + 100 * 6 + 2 + 16 + 64;
    let model = (input + 200 * 5) as f64 / 1_000_000.0;
    let expected = corvid_types::effects::amount::Decimal::from_float(model + 0.05).unwrap().to_string();
    assert_eq!(caps["cost"], json!({ "bound_usd": expected }), "only bound_usd when known");
    assert_eq!(caps["budget_usd"], json!("1.00"));
    assert!(caps.get("max_cost_usd").is_none(), "the old figure is gone");
}

/// An unknown bound is `null` with a nonempty list of structured reasons.
#[test]
fn an_unknown_bound_lists_its_reasons() {
    let caps = agent_cost(&contract(), "loose");
    assert_eq!(caps["cost"]["bound_usd"], Value::Null);
    let reasons = caps["cost"]["unknown_because"].as_array().expect("reasons");
    let kinds: Vec<&str> = reasons.iter().map(|r| r["kind"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"no_max_tokens") && kinds.contains(&"no_max_length"), "{reasons:?}");
    assert!(kinds.contains(&"model_chosen_at_run_time"), "a build does not know the default model: {reasons:?}");
    for reason in reasons {
        assert_eq!(reason["subject"], "draft");
        assert!(!reason["message"].as_str().unwrap().is_empty());
    }
}

/// The contract lists each declared model with its prices as exact strings.
#[test]
fn the_contract_lists_models_with_exact_prices() {
    let models = serde_json::to_value(&contract().models).unwrap();
    assert_eq!(
        models,
        json!([{
            "name": "haiku",
            "provider": "anthropic",
            "input_per_million": "1",
            "output_per_million": "5",
            "cache_read_per_million": null,
            "cache_write_per_million": null,
            "priced_by": "declared"
        }])
    );
}

/// A served contract prices with the deployment's prices and default
/// model: a configured price replaces the declared one in the bound and the
/// list, and a prompt on the default model gets a known bound.
#[test]
fn a_served_contract_prices_with_the_deployments_prices() {
    let usd = |text: &str| corvid_types::effects::amount::Decimal::parse(text).unwrap();
    let served = compile_to_application_contract_priced(SRC, "app.cor", "", None, &|pricing| {
        pricing.configure(
            "haiku",
            None,
            ModelPrices { input_per_million: usd("2"), output_per_million: usd("10"), cache_read_per_million: None, cache_write_per_million: None, batch_per_million: None },
            PricedBy::Configured,
        );
    })
    .unwrap();
    let declared = agent_cost(&contract(), "brief")["cost"]["bound_usd"].as_str().unwrap().to_string();
    let configured = agent_cost(&served, "brief")["cost"]["bound_usd"].as_str().unwrap().to_string();
    let model_part = |bound: &str| usd(bound).checked_sub(&usd("0.05")).unwrap();
    assert_eq!(model_part(&configured), model_part(&declared).checked_mul(&usd("2")).unwrap(), "twice the prices, twice the model cost");
    let haiku = served.models.iter().find(|m| m.name == "haiku").unwrap();
    assert_eq!((haiku.input_per_million.as_deref(), haiku.priced_by), (Some("2"), PricedBy::Configured));
}

/// The assistant's view of an action carries the same bound a person sees.
#[test]
fn an_assistant_sees_the_same_bound() {
    let contract = contract();
    let ai = serde_json::to_value(corvid_abi::corvid_ai::emit_corvid_ai(&contract)).unwrap();
    let text = ai.to_string();
    let bound = agent_cost(&contract, "brief")["cost"]["bound_usd"].clone();
    assert!(text.contains(bound.as_str().unwrap()), "the assistant's view names the bound {bound}: {text}");
}

/// A `with batch` prompt's bound is at the model's batch prices (batch
/// requests BR-3), as the runtime charges it: here half the ordinary ones,
/// so half the bound.
#[test]
fn a_batch_prompts_bound_is_at_the_batch_prices() {
    const BATCHED: &str = r#"model haiku:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5
    batch_input_cost_per_million: $0.50
    batch_output_cost_per_million: $2.50

prompt now(text: String where len_between(1, 100)) -> String:
    route:
        _ -> haiku
    with max_tokens 200
    "Summarize: {text}"

prompt overnight(text: String where len_between(1, 100)) -> String:
    route:
        _ -> haiku
    with max_tokens 200
    with batch
    "Summarize: {text}"

public agent at_once(text: String where len_between(1, 100)) -> String:
    return now(text)

public agent later(text: String where len_between(1, 100)) -> String:
    return overnight(text)
"#;
    let contract = compile_to_application_contract_with_config(BATCHED, "app.cor", "", None).unwrap_or_else(|d| panic!("{d:#?}"));
    let bound = |agent: &str| {
        let text = agent_cost(&contract, agent)["cost"]["bound_usd"].as_str().unwrap_or_else(|| panic!("{agent} has a bound")).to_string();
        corvid_types::effects::amount::Decimal::parse(&text).unwrap()
    };
    let ordinary = bound("at_once");
    let batched = bound("later");
    assert_eq!(batched.checked_add(&batched).unwrap(), ordinary, "{batched} is half of {ordinary}");
}
