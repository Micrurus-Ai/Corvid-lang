//! A cost plan read back from its JSON prices exactly as the estimate it
//! was made from: what a built server prices its contract with when it
//! starts is what `corvid serve` prices from the compiler's tree.

use corvid_abi::contract_cost::ContractPricing;
use corvid_ast::Decl;
use corvid_types::effects::{cost_bound, plan_bound, CostBound, CostPlan};
use std::path::{Path, PathBuf};

fn examples_with_a_budget(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            examples_with_a_budget(&path, found);
        } else if path.extension().is_some_and(|ext| ext == "cor")
            && std::fs::read_to_string(&path).is_ok_and(|text| text.contains("@budget"))
        {
            found.push(path);
        }
    }
}

#[test]
fn a_cost_plan_read_back_prices_as_its_estimate_over_the_budgeted_examples() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut paths = Vec::new();
    examples_with_a_budget(&root, &mut paths);
    paths.sort();
    let (mut compared, mut known) = (0, 0);
    for path in &paths {
        let source = std::fs::read_to_string(path).unwrap();
        // An example kept to show a refusal does not compile; it has no
        // estimate to compare.
        let Ok(ir) = crate::compile_to_ir_with_config_at_path(&source, path, None) else { continue };
        let tokens = corvid_syntax::lex(&source).unwrap();
        let (file, _) = corvid_syntax::parse_file(&tokens);
        let resolved = crate::modules::resolve_at_path(&file, path, &|_| None);
        let typechecked = super::typecheck_driver_file(&file, &resolved, path, None).result;
        let registry = corvid_types::effect_registry_for(&file, typechecked.modules.as_ref(), None);
        let imports = typechecked.modules.as_ref().map(|modules| corvid_types::CostImports::for_root(modules, None));
        let declared = ContractPricing::declared(&file, imports.as_ref());
        let mut measured = ContractPricing::declared(&file, imports.as_ref());
        measured.count_reply_schemas(&ir);
        for decl in &file.decls {
            let Decl::Agent(agent) = decl else { continue };
            let Some(estimate) = corvid_types::compute_worst_case_cost_with_types(
                &file,
                &resolved,
                &registry,
                &agent.name.name,
                &typechecked.checked.types,
                &typechecked.checked.method_calls,
                imports.as_ref(),
            ) else {
                continue;
            };
            let json = serde_json::to_string(&CostPlan::of(&estimate)).unwrap();
            let read_back: CostPlan = serde_json::from_str(&json).unwrap();
            assert_eq!(read_back, CostPlan::of(&estimate), "{}: {}", path.display(), agent.name.name);
            for pricing in [&declared, &measured] {
                let bound = cost_bound(&estimate, pricing);
                assert_eq!(plan_bound(&read_back, pricing), bound, "{}: {}", path.display(), agent.name.name);
                known += matches!(bound, CostBound::Known(_)) as usize;
            }
            compared += 1;
        }
    }
    // The comparison means something only if it saw real bounds.
    assert!(compared >= 20, "only {compared} agents compared");
    assert!(known >= 5, "only {known} known bounds compared");
}
