//! `@budget` across `.cor` imports: a call into another module is charged
//! what the callee can cost there, through a `use` name or `alias.name`,
//! and through a module that calls into a third. It used to be charged
//! nothing, so an agent under `@budget($0.10)` could call an imported
//! $1.00 tool as often as it liked.

use corvid_driver::compile_to_ir_with_config_at_path;
use std::path::Path;

const BILLING: &str = r#"effect charge:
    cost: $1.00

public tool charge_card(amount: Int) -> Int uses charge

public agent bill(amount: Int) -> Int uses charge:
    return charge_card(amount)
"#;

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, source) in files {
        std::fs::write(dir.path().join(name), source).expect("write module");
    }
    dir
}

fn errors(dir: &Path, main: &str) -> Vec<String> {
    let path = dir.join("main.cor");
    std::fs::write(&path, main).expect("write main");
    match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

#[test]
fn a_use_import_is_charged_what_it_costs_in_its_module() {
    let dir = project(&[("billing.cor", BILLING)]);
    let main = "import \"./billing\" use bill, charge_card\n\n\
                @budget($0.10)\nagent checkout(amount: Int) -> Int:\n    \
                first = charge_card(amount)\n    return bill(amount)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("checkout") && m.contains("$2.000")), "{found:#?}");

    let within = main.replace("@budget($0.10)", "@budget($2.00)");
    assert_eq!(errors(dir.path(), &within), Vec::<String>::new(), "$2.00 is exactly the worst case");
}

#[test]
fn an_alias_import_is_charged_too() {
    let dir = project(&[("billing.cor", BILLING)]);
    let main = "import \"./billing\" as billing\n\n\
                @budget($1.50)\nagent checkout(amount: Int) -> Int:\n    \
                first = billing.charge_card(amount)\n    return billing.bill(amount)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("checkout") && m.contains("$2.000")), "{found:#?}");
}

#[test]
fn a_module_that_calls_into_a_third_is_charged_through_it() {
    let shop = "import \"./billing\" use bill\n\n\
                public agent buy(amount: Int) -> Int:\n    \
                first = bill(amount)\n    return bill(amount)\n";
    let dir = project(&[("billing.cor", BILLING), ("shop.cor", shop)]);
    let main = "import \"./shop\" use buy\n\n\
                @budget($1.00)\nagent checkout(amount: Int) -> Int:\n    return buy(amount)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("checkout") && m.contains("$2.000")), "{found:#?}");
}

#[test]
fn an_imported_loop_with_no_bound_leaves_the_budget_with_none() {
    let batch = "effect charge:\n    cost: $1.00\n\n\
                 public tool charge_card(amount: Int) -> Int uses charge\n\n\
                 public agent charge_all(items: List<Int>) -> Int uses charge:\n    \
                 for item in items:\n        sent = charge_card(item)\n    return 0\n";
    let dir = project(&[("batch.cor", batch)]);
    let main = "import \"./batch\" use charge_all\n\n\
                @budget($100.00)\nagent checkout(items: List<Int>) -> Int:\n    return charge_all(items)\n";
    let found = errors(dir.path(), main);
    assert!(found.iter().any(|m| m.contains("no bound")), "{found:#?}");
}
