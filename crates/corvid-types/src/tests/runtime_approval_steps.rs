//! A call the runtime asks a person about itself is an approval step of the
//! entry point that reaches it, as an `approve` is
//! (`docs/proposals/an-untrusted-mcp-call-is-an-approval-step.md`): a call to
//! an MCP server `corvid.toml` does not trust, and a call to a
//! confidence-gated tool. It lets the entry point declare `@approval`
//! (no E0108), counts toward `reviewers:` (W0102), and, for an untrusted MCP
//! call with no `@approval` to approve it, is warned (W0103).

use super::*;

const TRUST: &str = r#"
[mcp.servers.search]
command = ["search-server"]

[mcp.servers.notes]
command = ["notes-server"]
trust = "autonomous"
"#;

fn config() -> crate::config::CorvidConfig {
    toml::from_str(TRUST).expect("the test's corvid.toml parses")
}

const POLICY: &str = r#"@approval(role: "reviewer", risk: "outside_tool", data: "internal", expires_ms: 900000, max_cost_usd: $1.0, irreversible: false)"#;

fn program(policy: &str, body: &str) -> String {
    format!(
        r#"
identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        reviewer: "approvals.decide"

effect sure_enough:
    trust: autonomous_if_confident(0.9)

tool mcp_call(server_name: String, tool_name: String, args_json: String) -> Result<String, String>
tool guess(q: String) -> String uses sure_enough

agent ask(q: String) -> Result<String, String>:
    return mcp_call("search", "lookup", q)

{policy}
action look_up(q: String) -> String requires permission("board.edit"):
{body}
    return "done"
"#
    )
}

fn codes(checked: &Checked) -> Vec<String> {
    checked.errors.iter().map(|error| format!("[{}] {}", error.kind.code(), error.kind.message())).collect()
}

fn warned(checked: &Checked, code: &str) -> Vec<String> {
    checked.warnings.iter().filter(|warning| warning.kind.code() == code).map(|warning| warning.kind.message()).collect()
}

#[test]
fn an_untrusted_mcp_call_is_the_step_an_approval_policy_is_for() {
    let checked = check_with_config(&program(POLICY, "    found = ask(q)"), &config());
    assert!(checked.errors.is_empty(), "{:?}", codes(&checked));
    assert!(warned(&checked, "W0103").is_empty(), "{:?}", checked.warnings);
    assert!(warned(&checked, "W0102").is_empty(), "one step: {:?}", checked.warnings);
}

#[test]
fn a_trusted_server_or_no_corvid_toml_asks_nothing_so_a_policy_has_nothing_to_approve() {
    let trusted = program(POLICY, "    found = mcp_call(\"notes\", \"list\", \"{}\")");
    let checked = check_with_config(&trusted, &config());
    assert!(codes(&checked).iter().any(|error| error.starts_with("[E0108]")), "{:?}", codes(&checked));
    let undeclared = check(&program(POLICY, "    found = ask(q)"));
    assert!(codes(&undeclared).iter().any(|error| error.starts_with("[E0108]")), "{:?}", codes(&undeclared));
}

#[test]
fn an_untrusted_mcp_call_with_no_approval_policy_is_warned_by_name() {
    let checked = check_with_config(&program("", "    found = ask(q)"), &config());
    assert!(checked.errors.is_empty(), "it compiles, as it did: {:?}", codes(&checked));
    let warnings = warned(&checked, "W0103");
    assert_eq!(
        warnings,
        ["action `look_up` calls the tool `lookup` on MCP server `search`, which corvid.toml does not trust, so each call needs a person's approval; action `look_up` has no `@approval(...)`, so nobody can give it and the call is refused every time"],
    );
    let warning = checked.warnings.iter().find(|warning| warning.kind.code() == "W0103").unwrap();
    assert!(warning.kind.stops_compiling(), "it will stop compiling, so `corvid upgrade check` lists it");
    let hint = warning.kind.hint().unwrap();
    assert!(hint.contains("@approval(") && hint.contains("trust = \"autonomous\"") && hint.contains("[mcp.servers.search]"), "{hint}");
}

#[test]
fn an_untrusted_mcp_call_and_an_approve_are_two_steps() {
    let checked = check_with_config(&program(POLICY, "    approve LookUp(q)\n    found = ask(q)"), &config());
    assert!(checked.errors.is_empty(), "{:?}", codes(&checked));
    let warnings = warned(&checked, "W0102");
    assert_eq!(warnings.len(), 1, "{:?}", checked.warnings);
    assert!(warnings[0].contains("LookUp, mcp:search:lookup"), "{warnings:?}");
}

#[test]
fn a_confidence_gated_tool_is_a_step_too() {
    let alone = check_with_config(&program(POLICY, "    found = guess(q)"), &config());
    assert!(alone.errors.is_empty(), "{:?}", codes(&alone));
    let with_approve = check_with_config(&program(POLICY, "    approve LookUp(q)\n    found = guess(q)"), &config());
    let warnings = warned(&with_approve, "W0102");
    assert!(warnings.len() == 1 && warnings[0].contains("LookUp, ConfidenceGate:guess"), "{:?}", with_approve.warnings);
    // Not an MCP call, so nothing new is warned without a policy.
    let without = check_with_config(&program("", "    found = guess(q)"), &config());
    assert!(without.errors.is_empty() && without.warnings.iter().all(|warning| warning.kind.code() != "W0103"), "{:?}", without.warnings);
}

// A server named when the program runs (readiness 383). Which server the
// name picks cannot be known when checking, and assuming a trusted one
// would be trust nobody declared, so the call counts as one that may ask
// whenever corvid.toml declares a server it does not trust.

const PICKED_AT_RUN_TIME: &str = "    found = mcp_call(q, \"lookup\", \"{}\")";

#[test]
fn a_server_named_at_run_time_is_the_step_an_approval_policy_is_for() {
    let checked = check_with_config(&program(POLICY, PICKED_AT_RUN_TIME), &config());
    assert!(checked.errors.is_empty(), "no E0108: {:?}", codes(&checked));
    assert!(warned(&checked, "W0103").is_empty(), "{:?}", checked.warnings);
}

#[test]
fn a_server_named_at_run_time_with_no_approval_policy_is_warned_with_the_servers_it_may_reach() {
    let checked = check_with_config(&program("", PICKED_AT_RUN_TIME), &config());
    assert!(checked.errors.is_empty(), "it compiles, as it did: {:?}", codes(&checked));
    assert_eq!(
        warned(&checked, "W0103"),
        ["action `look_up` calls the tool `lookup` on an MCP server named when it runs, which may be one corvid.toml does not trust (`search`), so such a call needs a person's approval; action `look_up` has no `@approval(...)`, so nobody can give it and such a call is refused every time"],
    );
    let warning = checked.warnings.iter().find(|warning| warning.kind.code() == "W0103").unwrap();
    let hint = warning.kind.hint().unwrap();
    assert!(hint.contains("every server it may name") && hint.contains("`[mcp.servers.search]`"), "{hint}");
}

#[test]
fn a_server_named_at_run_time_asks_nothing_when_every_declared_server_is_trusted() {
    // `search` is declared too: the program's `ask` names it, and a server
    // corvid.toml does not declare is refused (E0290).
    let trusted: crate::config::CorvidConfig = toml::from_str(
        "[mcp.servers.notes]\ncommand = [\"notes-server\"]\ntrust = \"autonomous\"\n\n[mcp.servers.search]\ncommand = [\"search-server\"]\ntrust = \"autonomous\"\n",
    )
    .unwrap();
    let with_policy = check_with_config(&program(POLICY, PICKED_AT_RUN_TIME), &trusted);
    assert!(codes(&with_policy).iter().any(|error| error.starts_with("[E0108]")), "{:?}", codes(&with_policy));
    let without = check_with_config(&program("", PICKED_AT_RUN_TIME), &trusted);
    assert!(without.errors.is_empty() && warned(&without, "W0103").is_empty(), "{:?} {:?}", codes(&without), without.warnings);
}

#[test]
fn a_server_named_at_run_time_and_an_approve_are_two_steps() {
    let checked = check_with_config(&program(POLICY, &format!("    approve LookUp(q)\n{PICKED_AT_RUN_TIME}")), &config());
    assert!(checked.errors.is_empty(), "{:?}", codes(&checked));
    let warnings = warned(&checked, "W0102");
    assert!(warnings.len() == 1 && warnings[0].contains("LookUp, mcp:...:lookup"), "{:?}", checked.warnings);
}

// An `approve` written in an imported module (readiness 383) is a step of
// the entry point that reaches it, as one written in its own file is.

fn check_importing(review: &str, root: &str) -> Checked {
    let modules = super::module_resolution_from_source("./review", "review", review, &[]);
    let tokens = lex(root).expect("lex failed");
    let (file, perr) = parse_file(&tokens);
    assert!(perr.is_empty(), "parse errors: {perr:?}");
    let resolved = resolve(&file);
    assert!(resolved.errors.is_empty(), "resolve errors: {:?}", resolved.errors);
    crate::typecheck_with_config_and_modules(&file, &resolved, Some(&config()), &modules)
}

fn importing_program(policy: &str, body: &str) -> String {
    format!(
        r#"import "./review" as review

identity users:
    provider google
    provisioning:
        first_login: open
        tenant: fixed("public")
    roles:
        editor: "board.edit"
        reviewer: "approvals.decide"

tool mcp_call(server_name: String, tool_name: String, args_json: String) -> Result<String, String>

{policy}
action refund(id: String) -> String requires permission("board.edit"):
{body}
    return review.sign_off(id)
"#
    )
}

const REVIEW: &str = "public agent sign_off(id: String) -> String:\n    approve Refund(id)\n    return id\n";

#[test]
fn an_approve_in_an_imported_module_is_the_step_an_approval_policy_is_for() {
    let checked = check_importing(REVIEW, &importing_program(POLICY, "    pass"));
    assert!(checked.errors.is_empty(), "no E0108: {:?}", codes(&checked));
    let missing = check_importing(REVIEW, &importing_program("", "    pass"));
    assert!(
        codes(&missing).iter().any(|error| error.starts_with("[E0108]") && error.contains("can reach an `approve`")),
        "an imported `approve` needs a policy as one written here does: {:?}",
        codes(&missing)
    );
}

#[test]
fn an_approve_in_an_imported_module_counts_toward_the_reviewer_rule() {
    let checked = check_importing(REVIEW, &importing_program(POLICY, "    found = mcp_call(\"search\", \"lookup\", id)"));
    assert!(checked.errors.is_empty(), "{:?}", codes(&checked));
    let warnings = warned(&checked, "W0102");
    assert!(warnings.len() == 1 && warnings[0].contains("mcp:search:lookup, Refund"), "{:?}", checked.warnings);
}

#[test]
fn a_role_an_imported_approve_names_must_be_declared() {
    let review = "public agent sign_off(id: String) -> String:\n    approve Refund(id) by \"treasury\"\n    return id\n";
    let checked = check_importing(review, &importing_program(POLICY, "    pass"));
    assert!(
        codes(&checked).iter().any(|error| error.contains("an `approve` in an imported module that action `refund` can reach names the reviewer role `treasury`")),
        "{:?}",
        codes(&checked)
    );
}

/// A connector's operation gated on confidence is an approval step as a
/// tool is, so an action that calls one may declare `@approval`.
#[test]
fn a_gated_connector_operation_lets_an_action_declare_approval() {
    let operation = "connector oracle:
    base_url: \"https://oracle.example\"
    timeout: 10s
    redirects: never
    modes: [real]
    published: no
    operation guess(q: String) -> String uses sure_enough:
        GET \"/guess/{q}\"
";
    let source = program(POLICY, "    answer = guess(q)");
    let with_operation = source.replace("tool guess(q: String) -> String uses sure_enough
", operation);
    assert_ne!(source, with_operation);
    for source in [source, with_operation] {
        let checked = check(&source);
        assert!(checked.errors.is_empty(), "{:#?}", codes(&checked));
    }
}
