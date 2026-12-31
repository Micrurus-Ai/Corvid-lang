//! A connector declared in an imported module reaches the program that
//! runs, and a connector's names are one name across the program.
//!
//! Both engines run a connector operation by its name, and check a
//! connector's mode, credential and hosts by the connector's name, so two
//! files may not declare connectors of one name, connector operations of
//! one name, or an operation and a tool of one name. Each such clash is
//! refused when the program is checked (E0345), at the declaration met
//! second: the root file first, then the modules in the order of their
//! paths.

use corvid_driver::compile_to_ir_with_config_at_path;
use std::path::PathBuf;

fn connector(name: &str, operation: &str) -> String {
    format!(
        "connector {name}:\n    hosts: allowed_hosts\n    timeout: 10s\n    redirects: never\n    published: no\n    modes: [real]\n    \
         operation {operation}(url: String) -> Response<String> uses http_read:\n        GET url\n        response: text\n\n"
    )
}

const EFFECT: &str = "effect http_read:\n    cost: 1.0\n\n";

/// A module declaring `connector` with `operation`, and a public agent
/// `agent` calling it.
fn module(connector_name: &str, operation: &str, agent: &str) -> String {
    format!(
        "{EFFECT}{}public agent {agent}(url: String) -> String uses http_read:\n    return {operation}(url).body()\n",
        connector(connector_name, operation)
    )
}

/// A project of `main` and the modules `files`, each `(name, source)`.
fn project(main: &str, files: &[(&str, String)]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    for (name, source) in files {
        std::fs::write(dir.path().join(format!("{name}.cor")), source).unwrap();
    }
    let path = dir.path().join("main.cor");
    std::fs::write(&path, main).unwrap();
    (dir, path)
}

fn errors(main: &str, files: &[(&str, String)]) -> Vec<String> {
    let (_dir, path) = project(main, files);
    match compile_to_ir_with_config_at_path(main, &path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| format!("[{}] {}", d.code, d.message)).collect(),
    }
}

#[test]
fn a_modules_connector_is_in_the_program_that_runs() {
    let main = "import \"./web\" use read\n\nagent main(url: String) -> String:\n    return read(url)\n";
    let files = [("web", module("web", "fetch", "read"))];
    let (_dir, path) = project(main, &files);
    let ir = compile_to_ir_with_config_at_path(main, &path, None).unwrap_or_else(|d| panic!("{d:#?}"));
    let web = ir.connectors.iter().find(|c| c.name == "web").expect("the module's connector is in the program");
    let fetch = web.operations.iter().find(|op| op.name == "fetch").expect("its operation");
    assert!(
        ir.tools.iter().any(|tool| tool.id == fetch.tool_id && tool.name == "fetch"),
        "the operation names the module's tool by the program's id"
    );
    let specs = corvid_runtime::connectors::connector_calls_from_ir(&ir);
    assert_eq!(specs.get("fetch").map(|spec| spec.connector.as_str()), Some("web"), "the runtime has the operation's spec");
}

#[test]
fn two_modules_may_not_declare_connectors_of_one_name() {
    let main = "import \"./a\" use first\nimport \"./b\" use second\n\nagent main(url: String) -> String:\n    return first(url) + second(url)\n";
    let found = errors(main, &[("a", module("web", "fetch_a", "first")), ("b", module("web", "fetch_b", "second"))]);
    assert!(
        found.iter().any(|e| e.starts_with("[E0345]") && e.contains("the connector name `web` is also declared by")),
        "{found:#?}"
    );
}

#[test]
fn two_modules_may_not_declare_connector_operations_of_one_name() {
    let main = "import \"./a\" use first\nimport \"./b\" use second\n\nagent main(url: String) -> String:\n    return first(url) + second(url)\n";
    let found = errors(main, &[("a", module("web_a", "fetch", "first")), ("b", module("web_b", "fetch", "second"))]);
    assert!(
        found.iter().any(|e| e.starts_with("[E0345]") && e.contains("the connector operation `fetch` is also declared, as a connector operation, by")),
        "{found:#?}"
    );
}

#[test]
fn a_modules_connector_operation_may_not_take_a_tool_name_of_the_root_file() {
    let main = "import \"./web\" use read\n\ntool fetch(url: String) -> String\n\nagent main(url: String) -> String:\n    return read(url)\n";
    let found = errors(main, &[("web", module("web", "fetch", "read"))]);
    assert!(
        found.iter().any(|e| e.starts_with("[E0345]") && e.contains("the connector operation `fetch` is also declared, as a tool, by")),
        "{found:#?}"
    );
}

#[test]
fn a_modules_tool_may_not_take_the_name_of_a_connector_operation() {
    let main = "import \"./a\" use first\nimport \"./b\" use second\n\nagent main(url: String) -> String:\n    return first(url) + second(url)\n";
    let b = "tool fetch(url: String) -> String\n\npublic agent second(url: String) -> String:\n    return fetch(url)\n".to_string();
    let found = errors(main, &[("a", module("web", "fetch", "first")), ("b", b)]);
    assert!(
        found.iter().any(|e| e.starts_with("[E0345]") && e.contains("the tool `fetch` has the name of a connector operation declared by")),
        "{found:#?}"
    );
}

#[test]
fn one_module_imported_by_two_files_is_one_declaration() {
    let main = "import \"./web\" use read\nimport \"./more\" use again\n\nagent main(url: String) -> String:\n    return read(url) + again(url)\n";
    let more = "import \"./web\" use read\n\npublic agent again(url: String) -> String:\n    return read(url)\n".to_string();
    let found = errors(main, &[("web", module("web", "fetch", "read")), ("more", more)]);
    assert_eq!(found, Vec::<String>::new());
}

/// What an imported agent does through a connector's operation counts
/// against the caller's own promise, as through a tool.
#[test]
fn an_imported_agent_that_calls_an_irreversible_operation_is_not_reversible() {
    let lasting = "effect http_read:
    cost: 1.0
    reversible: false
    trust: autonomous

";
    let web = module("web", "fetch", "read").replace(EFFECT, lasting);
    let main = "import \"./web\" use read

@reversible
agent main(url: String) -> String:
    return read(url)
";
    let found = errors(main, &[("web", web)]);
    assert!(found.iter().any(|error| error.starts_with("[E0250]")), "{found:#?}");
    assert_eq!(errors(main, &[("web", module("web", "fetch", "read"))]), Vec::<String>::new(), "one that can be undone is allowed");
}
