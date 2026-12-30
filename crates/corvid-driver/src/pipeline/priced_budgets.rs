//! The compile-time `@budget` check, priced (model prices MP-4c).
//!
//! The type checker holds a budgeted agent to the costs its effects declare.
//! Once the program is lowered, this also holds it to the bound the
//! contract publishes for it: its model calls priced at their declared
//! prices, with each reply schema measured from the IR, plus its tools'
//! declared costs (`ContractPricing`, the one pricing). An agent whose
//! known bound is over its `@budget` does not compile, so a budget a run
//! would pass is caught before the run. Where the bound is not known (a
//! call with no `max_tokens`, the deployment's default model), the run's
//! own budget check still holds it, and the agent's `@budget` gets a
//! warning (`W0252`) that says so and names each reason in the words the
//! contract publishes them in, so a clean build never reads as a budget
//! that was checked.

use super::{Diagnostic, DriverTypecheck};
use corvid_abi::contract_cost::ContractPricing;
use corvid_ast::{Decl, File};
use corvid_ir::IrFile;
use corvid_resolve::Resolved;
use corvid_types::effects::{canonical_dimension_name, cost_bound, numeric_constraint_value, CostBound, CostNodeKind, CostTreeNode};
use corvid_types::{TypeError, TypeErrorKind};

/// What the priced `@budget` check found: the agents whose known bound is
/// over their budget, and the budgets it could not check.
#[derive(Default)]
pub(super) struct PricedBudgets {
    pub(super) errors: Vec<Diagnostic>,
    pub(super) warnings: Vec<Diagnostic>,
}

pub(super) fn priced_budget_diagnostics(file: &File, resolved: &Resolved, typechecked: &DriverTypecheck, ir: &IrFile) -> PricedBudgets {
    let config = typechecked.config.as_ref();
    // The budget is the IR's, exact (exact money XM-1): the one amount the
    // interpreter and native code hold the agent to. The source gives the
    // span to point at.
    let budgeted: Vec<_> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Agent(agent) => {
                let budget = ir.agents.iter().find(|lowered| lowered.name == agent.name.name)?.cost_budget?;
                let span = agent
                    .constraints
                    .iter()
                    .filter(|constraint| canonical_dimension_name(&constraint.dimension.name) == "cost")
                    .find(|constraint| numeric_constraint_value(constraint) == Some(budget))?
                    .span;
                Some((agent, budget, span))
            }
            _ => None,
        })
        .collect();
    if budgeted.is_empty() {
        return PricedBudgets::default();
    }
    let registry = corvid_types::effect_registry_for(file, typechecked.modules.as_ref(), config);
    let imports = typechecked.modules.as_ref().map(|modules| corvid_types::CostImports::for_root(modules, config));
    let mut pricing = ContractPricing::declared(file, imports.as_ref());
    pricing.count_reply_schemas(ir);
    price_with_project(&mut pricing, config);
    let mut diagnostics = Vec::new();
    let mut warnings = Vec::new();
    for (agent, budget, span) in budgeted {
        let name = agent.name.name.as_str();
        let Some(estimate) = corvid_types::compute_worst_case_cost_with_types(
            file,
            resolved,
            &registry,
            name,
            &typechecked.checked.types,
            &typechecked.checked.method_calls,
            imports.as_ref(),
        ) else {
            continue;
        };
        let bound = match cost_bound(&estimate, &pricing) {
            CostBound::Known(bound) => bound,
            // The reasons are the bound's own, which the contract publishes
            // as `unknown_because`: one derivation, two readers.
            CostBound::Unknown(reasons) => {
                let declared = estimate.dimensions.get("cost").copied().filter(|cost| *cost > corvid_types::effects::amount::Decimal::ZERO);
                warnings.push(unchecked_budget(name, budget, declared, span, &reasons));
                continue;
            }
        };
        if bound <= budget {
            continue;
        }
        let mut prompts = Vec::new();
        priced_prompts(&estimate.tree, &mut prompts);
        let message = format!(
            "cost: {} > {} budget, with its model calls priced {} ({})",
            corvid_types::effects::format_numeric_dimension("cost", bound),
            corvid_types::effects::format_numeric_dimension("cost", budget),
            // What the bound was worked out from: a deployment that runs
            // with another `corvid.toml` has another bound.
            if pricing.is_configured() {
                "as this project's `corvid.toml` and their declarations price them, each at the dearest model it can move to when it fails (`fall_back_to`)"
            } else {
                "at their declared prices"
            },
            if prompts.is_empty() { "its tools' declared costs".to_string() } else { format!("prompts: {}", prompts.join(", ")) },
        );
        diagnostics.push(Diagnostic::from(TypeError::with_guarantee(
            TypeErrorKind::EffectConstraintViolation { agent: name.to_string(), dimension: "cost".to_string(), message },
            span,
            "budget.compile_time_ceiling",
        )));
    }
    PricedBudgets { errors: diagnostics, warnings }
}

/// Prices `pricing` as the project's own `corvid.toml` does, over the
/// declared prices: its `[llm.models]` prices, and the models a failed call
/// moves to (`fall_back_to`), by the rule a running program prices by
/// (`ModelCatalog::price_contract`). A deployment may run with another file
/// (`CORVID_CONFIG`), which nothing here can see: its budget is held while
/// it runs, and its server prices the contract again when it starts.
///
/// A file that cannot be read leaves every bound unknown, saying why: a
/// run with it does not start.
pub(super) fn price_with_project(pricing: &mut ContractPricing, config: Option<&corvid_types::CorvidConfig>) {
    let Some(path) = config.and_then(|config| config.source.as_deref()) else { return };
    match corvid_runtime::ModelCatalog::load_from_path(path) {
        Ok(Some(catalog)) => catalog.price_contract(pricing),
        Ok(None) => {}
        Err(error) => pricing.set_unreadable(error.to_string()),
    }
}

/// The warning for agent `name`'s `@budget` of `budget`, at `span`, whose
/// priced bound has none for `reasons`: each in the contract's own words,
/// once. `declared` is the worst case of the costs its effects declare,
/// when they declare any: the type checker held the budget to that, so the
/// warning says the budget was checked against those and not against what
/// the models charge.
fn unchecked_budget(
    name: &str,
    budget: corvid_types::effects::amount::Decimal,
    declared: Option<corvid_types::effects::amount::Decimal>,
    span: corvid_ast::Span,
    reasons: &[corvid_types::effects::UnknownReason],
) -> Diagnostic {
    let mut said: Vec<&str> = Vec::new();
    for reason in reasons {
        if !said.contains(&reason.message.as_str()) {
            said.push(&reason.message);
        }
    }
    Diagnostic {
        origin: None,
        span,
        // The amounts as written: money is exact (exact money XM-1).
        message: match declared {
            Some(declared) => format!(
                "the ${budget} budget of agent `{name}` is checked while compiling only against the costs its effects declare (at most ${declared}), not against what its models charge, because that has no bound here: {}",
                said.join(" "),
            ),
            None => format!(
                "the ${budget} budget of agent `{name}` is not checked while compiling, because what the agent can cost has no bound here: {}",
                said.join(" "),
            ),
        },
        hint: Some("The budget is still held while the program runs, against what each call actually costs. To have it checked while compiling against what the models charge, give each of the reasons above a bound.".to_string()),
        code: "W0252",
    }
}

/// The prompts a bound priced, once each, in the order the tree reaches them.
fn priced_prompts(node: &CostTreeNode, out: &mut Vec<String>) {
    if node.kind == CostNodeKind::Prompt && !out.contains(&node.name) {
        out.push(node.name.clone());
    }
    for child in &node.children {
        priced_prompts(child, out);
    }
}
