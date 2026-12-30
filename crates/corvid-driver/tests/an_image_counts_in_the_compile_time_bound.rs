//! A prompt's image counts in the compile-time `@budget` bound at its
//! model's published ceiling, the number the runtime counts it at, so a
//! budgeted vision agent is held to its budget before it runs. A model with
//! no published ceiling leaves the bound unknown, naming the model, and
//! the run's own budget holds it, as before.

use corvid_abi::contract_cost::ContractPricing;
use corvid_driver::compile_to_ir;
use corvid_runtime::model_declarations::ModelDeclaration;
use corvid_types::effects::Pricing;

/// Models of each kind the ceilings know, and two they do not: an OpenAI
/// family the table does not list, and a provider that publishes none.
const MODELS: &str = r#"model haiku:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5

model opus:
    provider: anthropic
    name: "claude-opus-4-7"
    input_cost_per_million: $15
    output_cost_per_million: $75

model fourmini:
    provider: openai
    name: "gpt-4o-mini"
    input_cost_per_million: $0.15
    output_cost_per_million: $0.60

model fivefive:
    provider: openai
    name: "gpt-5.5"
    input_cost_per_million: $2
    output_cost_per_million: $8

model unlisted:
    provider: openai
    name: "vision-preview"
    input_cost_per_million: $1
    output_cost_per_million: $1

model local:
    provider: ollama
    name: "llava"
    input_cost_per_million: $1
    output_cost_per_million: $1
"#;

/// The compile-time bound counts one image on each model at the number the
/// runtime counts it at: from the declarations alone, and as a server that
/// prices its contract with its runtime sees it. The runtime's estimate
/// for one image is never more than the bound counts.
#[test]
fn the_bound_and_the_runtime_count_one_image_alike_on_every_model() {
    let tokens = corvid_syntax::lex(MODELS).unwrap();
    let (file, errors) = corvid_syntax::parse_file(&tokens);
    assert!(errors.is_empty(), "{errors:?}");
    let declared = ContractPricing::declared(&file, None);
    let ir = compile_to_ir(MODELS).unwrap_or_else(|d| panic!("{d:#?}"));
    let runtime = corvid_runtime::Runtime::builder().build();
    for model in &ir.models {
        runtime.register_model_declaration(&ModelDeclaration::from_ir(model));
    }
    let mut served = declared.clone();
    runtime.price_contract(&mut served);

    let mut known = 0;
    for model in &ir.models {
        let name = model.name.as_str();
        let at_run_time = runtime.image_token_ceiling(name);
        assert_eq!(declared.image_tokens(name), at_run_time, "{name}: the declarations and the runtime");
        assert_eq!(served.image_tokens(name), at_run_time, "{name}: a served contract and the runtime");
        let Some(ceiling) = at_run_time else { continue };
        known += 1;
        // What the runtime estimates one image on this model to cost.
        let estimate = runtime.describe_named_model(name, corvid_runtime::PromptSize::new(0, 1), 0).unwrap().cost_estimate;
        let price = model.price.as_ref().expect("priced").input_per_million.to_float();
        let counted = ceiling as f64 * price / 1_000_000.0;
        assert!(estimate <= counted * (1.0 + 1e-9), "{name}: the runtime estimates {estimate}, the bound counts {counted}");
        assert!(estimate >= counted * (1.0 - 1e-9), "{name}: the runtime estimates {estimate}, the bound counts {counted}");
    }
    assert_eq!(known, 4, "four of the models have a published ceiling");
    assert_eq!(declared.image_tokens("unlisted"), None);
    assert_eq!(declared.image_tokens("local"), None);
}

const VISION: &str = r#"import "std:io" use PromptImage

MODELS
prompt look(photo: PromptImage) -> String:
    route:
        _ -> MODEL
    with max_tokens 200
    "Describe {photo}"

@budget(BUDGET)
agent describe(photo: PromptImage) -> String:
    return look(photo)
"#;

fn compile_errors(model: &str, budget: &str) -> Vec<String> {
    let source = VISION.replace("MODELS", MODELS).replace("MODEL", model).replace("BUDGET", budget);
    match compile_to_ir(&source) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

/// On `haiku` the image counts 1,568 tokens: with the text (`Describe
/// [image]`, 16 bytes, and 80 of framing) that is 1,664 input tokens at $1
/// and 200 output at $5 a million, $0.002664. A budget below it does not
/// compile; one at it does.
#[test]
fn a_budgeted_vision_agent_over_its_bound_does_not_compile() {
    let found = compile_errors("haiku", "$0.002");
    assert!(found.iter().any(|m| m.contains("$0.002664") && m.contains("look")), "{found:#?}");
    assert_eq!(compile_errors("haiku", "$0.002664"), Vec::<String>::new());
}

/// A model with no published ceiling leaves the bound unknown, so the
/// budget is left to the run's own check, as before: nothing new is
/// refused.
#[test]
fn a_vision_agent_on_a_model_with_no_ceiling_still_compiles() {
    assert_eq!(compile_errors("unlisted", "$0.000001"), Vec::<String>::new());
    assert_eq!(compile_errors("local", "$0.000001"), Vec::<String>::new());
}
