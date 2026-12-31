//! `corvid upgrade check` lists what will stop compiling, before you
//! upgrade (`docs/proposals/upgrades-without-pain.md`, slice 1).
//!
//! The stability rule is that anything a later release refuses is a
//! warning in this one first. So the release a project is on already
//! knows what must change: `upgrade check` lists each such line and says
//! whether `upgrade apply` rewrites it, and `upgrade apply` makes the
//! rewrite `corvid fmt` makes. A project with nothing listed is ready.

use std::path::Path;
use std::process::{Command, Output};

const OLD: &str = "fn double(n: Int) -> Int:
    return n * 2

agent main() -> Int:
    doubled = [1, 2, 3].map(fn (n) -> double(n))
    return doubled.length()
";

fn corvid(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_corvid")).args(args).current_dir(dir).output().unwrap()
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn project(source: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("main.cor"), source).unwrap();
    dir
}

#[test]
fn check_lists_each_line_that_will_stop_compiling_and_what_fixes_it() {
    let dir = project(OLD);
    let checked = corvid(dir.path(), &["upgrade", "check", "."]);
    let said = text(&checked);
    assert_eq!(checked.status.code(), Some(1), "something to change is a failing check: {said}");
    // The declaration on line 1 and the lambda on line 5, each by code.
    assert!(said.contains("main.cor:1 [deprecation] W0211"), "{said}");
    assert!(said.contains("main.cor:5 [deprecation] W0212"), "{said}");
    assert_eq!(said.matches("replacement=corvid upgrade apply").count(), 2, "{said}");
    // Nothing was changed by looking.
    assert_eq!(std::fs::read_to_string(dir.path().join("main.cor")).unwrap(), OLD);
}

#[test]
fn check_as_json_carries_the_line_and_the_code() {
    let dir = project(OLD);
    let checked = corvid(dir.path(), &["upgrade", "check", ".", "--json"]);
    let findings: serde_json::Value = serde_json::from_slice(&checked.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&checked)));
    let found: Vec<(String, u64)> = findings
        .as_array()
        .expect("an array of findings")
        .iter()
        .map(|finding| (finding["rule_id"].as_str().unwrap().to_string(), finding["line"].as_u64().unwrap()))
        .collect();
    assert_eq!(found, [("W0211".to_string(), 1), ("W0212".to_string(), 5)]);
}

#[test]
fn apply_rewrites_them_and_the_project_is_then_ready() {
    let dir = project(OLD);
    let applied = corvid(dir.path(), &["upgrade", "apply", "."]);
    assert!(applied.status.success(), "{}", text(&applied));
    let now = std::fs::read_to_string(dir.path().join("main.cor")).unwrap();
    assert!(now.starts_with("calc double(n: Int) -> Int:"), "{now}");
    assert!(now.contains(".map(n -> double(n))"), "{now}");

    let checked = corvid(dir.path(), &["upgrade", "check", "."]);
    assert_eq!(checked.status.code(), Some(0), "nothing left to change: {}", text(&checked));
    // And it is still the program it was.
    let compiled = corvid(dir.path(), &["check", "main.cor"]);
    assert!(compiled.status.success(), "{}", text(&compiled));
    assert!(!text(&compiled).contains("W021"), "no deprecation is left: {}", text(&compiled));
}

#[test]
fn a_project_with_nothing_to_change_passes() {
    let dir = project("calc double(n: Int) -> Int:\n    return n * 2\n");
    let checked = corvid(dir.path(), &["upgrade", "check", "."]);
    assert_eq!(checked.status.code(), Some(0), "{}", text(&checked));
}

#[test]
fn a_file_with_errors_is_reported_as_not_checked_never_passed_over() {
    let dir = project("fn double(n: Int) -> Int:\n    return missing(n)\n");
    let checked = corvid(dir.path(), &["upgrade", "check", "."]);
    let said = text(&checked);
    assert_eq!(checked.status.code(), Some(1), "{said}");
    assert!(said.contains("[unchecked]") && said.contains("this file has errors"), "{said}");
}

#[test]
fn a_type_with_options_is_listed_and_rewritten_to_a_choice() {
    let dir = project("type OrderId = String\n\ntype Order:\n    id: OrderId\n\ntype Status:\n    | Open\n    | Closed(reason: String)  # and why\n\nagent main() -> Status:\n    return Closed(\"sold\")\n");
    let checked = corvid(dir.path(), &["upgrade", "check", "."]);
    let said = text(&checked);
    assert_eq!(checked.status.code(), Some(1), "{said}");
    // The record and the alias above it are not listed.
    assert!(said.contains("main.cor:6 [deprecation] W0217"), "{said}");
    assert_eq!(said.matches("[deprecation]").count(), 1, "{said}");
    assert_eq!(said.matches("replacement=corvid upgrade apply").count(), 1, "{said}");

    let applied = corvid(dir.path(), &["upgrade", "apply", "."]);
    assert!(applied.status.success(), "{}", text(&applied));
    let now = std::fs::read_to_string(dir.path().join("main.cor")).unwrap();
    assert!(now.contains("choice Status:\n    Open\n    Closed(reason: String)  # and why\n"), "{now}");
    assert!(now.starts_with("type OrderId = String\n\ntype Order:\n    id: OrderId\n"), "{now}");

    let checked = corvid(dir.path(), &["upgrade", "check", "."]);
    assert_eq!(checked.status.code(), Some(0), "nothing left to change: {}", text(&checked));
}

/// The list is the compiler's: every warning marked as "will stop
/// compiling" is one `upgrade check` reports, and the seven this release
/// has are all marked.
#[test]
fn the_warnings_this_release_deprecates_are_the_ones_listed() {
    assert_eq!(corvid_types::STOPS_COMPILING, ["W0211", "W0212", "W0102", "W0103", "W0104", "W0704", "W0217"]);
    assert!(corvid_types::TypeWarningKind::ReviewerRuleMissing { subject: "route `/pay`".into(), steps: vec![] }.stops_compiling());
    assert!(corvid_types::TypeWarningKind::UntrustedMcpCallWithoutApproval {
        subject: "action `look_up`".into(),
        servers: vec!["search".into()],
        named_at_run_time: false,
        tool: Some("lookup".into()),
    }
    .stops_compiling());
    assert!(corvid_types::TypeWarningKind::FnKeywordDeprecated { name: "f".into() }.stops_compiling());
    assert!(corvid_types::TypeWarningKind::LambdaKeywordDeprecated.stops_compiling());
    assert!(corvid_types::TypeWarningKind::TypeWithOptionsDeprecated { name: "T".into(), first_option: "A".into() }.stops_compiling());
    assert!(!corvid_types::TypeWarningKind::BuiltinTypeHidden { name: "T".into() }.stops_compiling());
}

/// A server that declares no `timeout:` (W0704) is listed, and `apply`
/// writes `timeout: 30s` as its first line, indented as its entries, the
/// limit a built server already kept. A server that declares one, even
/// `none`, is left as it is.
#[test]
fn apply_gives_each_server_without_a_time_limit_the_one_it_had() {
    let source = "traces: none\n\nserver shop:\n  page language: \"en\"\n\n  route GET \"/stock\" -> json Int:\n    return 12\n\nserver desk:\n    timeout: none\n    route GET \"/count\" -> json Int:\n        return 3\n";
    let dir = project(source);
    let checked = corvid(dir.path(), &["upgrade", "check", "."]);
    let said = text(&checked);
    assert_eq!(checked.status.code(), Some(1), "{said}");
    assert!(said.contains("main.cor:3 [deprecation] W0704") && said.contains("replacement=corvid upgrade apply"), "{said}");
    assert!(said.contains("syntax.server_timeout occurrences=1"), "{said}");

    let applied = corvid(dir.path(), &["upgrade", "apply", "."]);
    assert!(applied.status.success(), "{}", text(&applied));
    let now = std::fs::read_to_string(dir.path().join("main.cor")).unwrap();
    assert_eq!(now, source.replace("server shop:\n", "server shop:\n  timeout: 30s\n"));
    let checked = corvid(dir.path(), &["upgrade", "check", "."]);
    assert_eq!(checked.status.code(), Some(0), "nothing left to change: {}", text(&checked));
}

/// A comment after the server's colon stays on the server's line, which it
/// describes, with LF and with CRLF line ends alike.
#[test]
fn apply_keeps_a_comment_on_the_server_s_own_line() {
    let source = "traces: none\n\nserver shop:  # the shop\n    route GET \"/stock\" -> json Int:\n        return 12\n";
    for (ends, source) in [("LF", source.to_string()), ("CRLF", source.replace('\n', "\r\n"))] {
        let dir = project(&source);
        let applied = corvid(dir.path(), &["upgrade", "apply", "."]);
        assert!(applied.status.success(), "{ends}: {}", text(&applied));
        let now = std::fs::read_to_string(dir.path().join("main.cor")).unwrap();
        let newline = if ends == "CRLF" { "\r\n" } else { "\n" };
        let expected = source.replace(&format!("server shop:  # the shop{newline}"), &format!("server shop:  # the shop{newline}    timeout: 30s{newline}"));
        assert_eq!(now, expected, "{ends}");
        let checked = corvid(dir.path(), &["upgrade", "check", "."]);
        assert_eq!(checked.status.code(), Some(0), "{ends}: nothing left to change: {}", text(&checked));
    }
}
