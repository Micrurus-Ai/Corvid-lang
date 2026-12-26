//! A call to an MCP server the project's `corvid.toml` does not declare is
//! refused when checked (`E0290`), naming the server, the file and the
//! lines to add. A server named at run time, and source checked with no
//! `corvid.toml`, stay a run-time answer.

use super::*;

fn config() -> crate::config::CorvidConfig {
    let mut config: crate::config::CorvidConfig = toml::from_str(
        "[mcp.servers.notes]\ncommand = [\"notes-server\"]\ntrust = \"autonomous\"\n\n[mcp.servers.search]\nurl = \"http://127.0.0.1:9/search\"\n",
    )
    .expect("the test's corvid.toml parses");
    config.source = Some(std::path::PathBuf::from("app/corvid.toml"));
    config
}

fn program(call: &str) -> String {
    format!(
        "tool mcp_call(server_name: String, tool_name: String, args_json: String) -> Result<String, String>\n\nagent main(q: String) -> Result<String, String>:\n    return {call}\n"
    )
}

fn undeclared(checked: &Checked) -> Vec<&TypeError> {
    checked.errors.iter().filter(|error| error.kind.code() == "E0290").collect()
}

#[test]
fn a_server_corvid_toml_does_not_declare_is_refused_by_name() {
    let source = program("mcp_call(\"noets\", \"list\", q)");
    let checked = check_with_config(&source, &config());
    let refused = undeclared(&checked);
    assert_eq!(refused.len(), 1, "one refusal for one call: {:?}", checked.errors);
    assert_eq!(
        refused[0].kind.message(),
        "this calls the MCP server `noets`, which `app/corvid.toml` does not declare, so the call would answer \"not configured\" every time it runs; it declares `notes`, `search`"
    );
    let at = refused[0].span;
    assert_eq!(&source[at.start..at.end], "\"noets\"", "the refusal points at the server's name");
    let hint = refused[0].kind.hint().expect("a hint");
    assert!(hint.starts_with("if you meant `notes`, write that name"), "{hint}");
    assert!(hint.contains("`corvid add mcp noets --url <address>`") && hint.contains("`[mcp.servers.noets]`") && hint.contains("`app/corvid.toml`"), "{hint}");
}

#[test]
fn a_name_close_to_none_suggests_none_and_an_empty_table_says_so() {
    let empty: crate::config::CorvidConfig = toml::from_str("name = \"app\"\n").unwrap();
    let checked = check_with_config(&program("mcp_call(\"weather\", \"today\", q)"), &empty);
    let refused = undeclared(&checked);
    assert_eq!(refused.len(), 1, "{:?}", checked.errors);
    assert!(refused[0].kind.message().ends_with("; it declares no MCP server"), "{}", refused[0].kind.message());
    assert!(refused[0].kind.message().contains("which `corvid.toml` does not declare"), "{}", refused[0].kind.message());
    assert!(refused[0].kind.hint().unwrap().starts_with("declare the server: run `corvid add mcp weather"), "{:?}", refused[0].kind.hint());
}

#[test]
fn a_declared_server_is_not_refused() {
    let checked = check_with_config(&program("mcp_call(\"search\", \"lookup\", q)"), &config());
    assert!(undeclared(&checked).is_empty(), "{:?}", checked.errors);
}

#[test]
fn a_server_named_at_run_time_is_left_to_the_run() {
    let checked = check_with_config(&program("mcp_call(q, \"lookup\", q)"), &config());
    assert!(undeclared(&checked).is_empty(), "{:?}", checked.errors);
}

#[test]
fn source_checked_with_no_corvid_toml_is_left_to_the_run() {
    let checked = check(&program("mcp_call(\"noets\", \"list\", q)"));
    assert!(undeclared(&checked).is_empty(), "{:?}", checked.errors);
}

#[test]
fn a_tool_of_another_name_is_not_an_mcp_call() {
    let source = "tool lookup(server_name: String, tool_name: String, args_json: String) -> Result<String, String>\n\nagent main(q: String) -> Result<String, String>:\n    return lookup(\"noets\", \"list\", q)\n";
    let checked = check_with_config(source, &config());
    assert!(undeclared(&checked).is_empty(), "{:?}", checked.errors);
}

#[test]
fn a_call_through_an_imported_module_is_refused_too() {
    let modules = super::module_resolution_from_source(
        "./tools",
        "tools",
        "public tool mcp_call(server_name: String, tool_name: String, args_json: String) -> Result<String, String>\n",
        &[],
    );
    let root = "import \"./tools\" as tools\n\nagent main(q: String) -> Result<String, String>:\n    return tools.mcp_call(\"noets\", \"list\", q)\n";
    let tokens = lex(root).expect("lex failed");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse errors: {perr:?}");
    let resolved = resolve(&file);
    assert!(resolved.errors.is_empty(), "resolve errors: {:?}", resolved.errors);
    let checked = crate::typecheck_with_config_and_modules(&file, &resolved, Some(&config()), &modules);
    assert_eq!(undeclared(&checked).len(), 1, "{:?}", checked.errors);
}
