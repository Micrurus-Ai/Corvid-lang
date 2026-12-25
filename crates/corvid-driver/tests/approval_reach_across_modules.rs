//! A route, schedule or exported agent that can reach a dangerous tool
//! without an approval is named (`E0110`) whether the agent on the way is
//! in the same file or in a module it imports. The dangerous call itself is
//! refused in its own module (`E0101`) either way; what this holds is that
//! the entry point in the importing file is named too, at the call that
//! leaves it.

use corvid_driver::{compile_to_ir_with_config_at_path, Diagnostic};
use std::path::Path;

fn diagnostics(dir: &Path, main: &str) -> Vec<Diagnostic> {
    let path = dir.join("main.cor");
    std::fs::write(&path, main).expect("write main");
    match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics,
    }
}

/// The `E0110` diagnostics in the importing file (no origin) naming
/// `entry`, with the text their span covers there.
fn named_here(found: &[Diagnostic], main: &str, entry: &str) -> Vec<String> {
    found
        .iter()
        .filter(|d| d.code == "E0110" && d.origin.is_none() && d.message.contains(entry))
        .map(|d| main[d.span.start..d.span.end].to_string())
        .collect()
}

const REFUNDS: &str = "public type Receipt:
    id: String

public tool issue_refund(id: String) -> Receipt dangerous

public agent refund(id: String) -> Receipt:
    return issue_refund(id)
";

const ROUTE: &str = "route POST /refunds/{id}";

fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    for (name, source) in files {
        std::fs::write(dir.path().join(name), source).expect("write module");
    }
    dir
}

#[test]
fn the_same_path_in_one_file_names_the_route() {
    let dir = project(&[]);
    let main = format!(
        "{REFUNDS}\ntraces: none\n\nserver refund_api:\n    route POST \"/refunds/{{id}}\" -> json Receipt:\n        return refund(path.id)\n"
    );
    let found = diagnostics(dir.path(), &main);
    assert_eq!(named_here(&found, &main, ROUTE), vec!["issue_refund(id)"], "{found:#?}");
}

#[test]
fn a_route_reaching_a_dangerous_tool_through_an_imported_agent_is_named() {
    let dir = project(&[("refunds.cor", REFUNDS)]);
    let main = "import \"./refunds\" use refund, Receipt

traces: none

server refund_api:
    route POST \"/refunds/{id}\" -> json Receipt:
        return refund(path.id)
";
    let found = diagnostics(dir.path(), main);
    assert_eq!(named_here(&found, main, ROUTE), vec!["refund(path.id)"], "{found:#?}");
    assert!(
        found.iter().any(|d| d.code == "E0101" && d.origin.is_some()),
        "the dangerous call is still refused in its own module: {found:#?}"
    );
}

#[test]
fn a_route_reaching_it_through_an_alias_is_named() {
    let dir = project(&[("refunds.cor", REFUNDS)]);
    let main = "import \"./refunds\" as refunds

traces: none

server refund_api:
    route POST \"/refunds/{id}\" -> json refunds.Receipt:
        return refunds.refund(path.id)
";
    let found = diagnostics(dir.path(), main);
    assert_eq!(named_here(&found, main, ROUTE), vec!["refunds.refund(path.id)"], "{found:#?}");
}

/// The agent on the way is two modules away, and the one in between calls
/// it through its own import.
#[test]
fn a_route_reaching_it_two_modules_away_is_named() {
    let flow = "import \"./refunds\" as refunds

public agent pay(id: String) -> String:
    receipt = refunds.refund(id)
    return receipt.id
";
    let dir = project(&[("refunds.cor", REFUNDS), ("flow.cor", flow)]);
    let main = "import \"./flow\" use pay

traces: none

server pay_api:
    route POST \"/pay/{id}\" -> json String:
        return pay(path.id)
";
    let found = diagnostics(dir.path(), main);
    assert_eq!(named_here(&found, main, "route POST /pay/{id}"), vec!["pay(path.id)"], "{found:#?}");
}

/// Inside the module, the agent reaches the tool through a method, by the
/// module's own record of what its method calls reach.
#[test]
fn a_route_reaching_it_through_a_method_inside_the_module_is_named() {
    let orders = "public type Receipt:
    id: String

tool issue_refund(id: String) -> Receipt dangerous

public type Order:
    id: String

extend Order:
    agent refund(order: Order) -> Receipt:
        return issue_refund(order.id)

public agent settle(order: Order) -> Receipt:
    return order.refund()
";
    let dir = project(&[("orders.cor", orders)]);
    let main = "import \"./orders\" use settle, Order, Receipt

traces: none

server orders_api:
    route POST \"/settle\" body Order -> json Receipt:
        return settle(body)
";
    let found = diagnostics(dir.path(), main);
    assert_eq!(named_here(&found, main, "route POST /settle"), vec!["settle(body)"], "{found:#?}");
}

/// An exported agent of the importing file is an entry point too.
#[test]
fn an_exported_agent_reaching_it_through_an_import_is_named() {
    let dir = project(&[("refunds.cor", REFUNDS)]);
    let main = "import \"./refunds\" use refund, Receipt

public agent refund_now(id: String) -> Receipt:
    return refund(id)
";
    let found = diagnostics(dir.path(), main);
    assert_eq!(named_here(&found, main, "agent `refund_now`"), vec!["refund(id)"], "{found:#?}");
}

/// An agent that asks before the dangerous call, in its module, gives the
/// route nothing to name. The route is then asked for its approval policy
/// (`E0108`, `E0706`), which already looks through the import.
#[test]
fn an_imported_agent_that_approves_is_not_named() {
    let approved = "public type Receipt:
    id: String

public tool issue_refund(id: String) -> Receipt dangerous

public agent refund(id: String) -> Receipt:
    approve IssueRefund(id)
    return issue_refund(id)
";
    let dir = project(&[("refunds.cor", approved)]);
    let main = "import \"./refunds\" use refund, Receipt

traces: none

server refund_api:
    route POST \"/refunds/{id}\" -> json Receipt:
        return refund(path.id)
";
    let found = diagnostics(dir.path(), main);
    assert!(!found.iter().any(|d| d.code == "E0110" || d.code == "E0101"), "{found:#?}");
    assert!(found.iter().any(|d| d.code == "E0108"), "{found:#?}");
}
