//! A tool, prompt or agent keeps its effects when it is imported from
//! another `.cor` file. A call into a module is checked as the same call
//! in one file is: what it returns is untrusted or grounded as its effect
//! row says, and the approval its trust tier requires is still required,
//! whether the effect is public or private to the module.
//!
//! An imported call once had its own copy of the tool-call check, with
//! none of this. Untrusted text fetched by an imported tool reached a
//! dangerous tool with no error, where the same program in one file was
//! refused.

use corvid_driver::compile_to_ir_with_config_at_path;
use std::path::Path;

/// `web_content` and `retrieval` are private to the module; `wire` is
/// private too, and is what makes `send_wire` need an approval.
const WEB: &str = r#"effect web_content:
    data: untrusted

effect retrieval:
    data: grounded

effect wire:
    trust: human_required
    reversible: false

public tool fetch_page(url: String) -> String uses web_content

public tool lookup(question: String) -> String uses retrieval

public tool search(question: String) -> String

public tool send_wire(recipient: String, amount: Float) -> String uses wire

public prompt extract_recipient(page: String) -> String uses web_content:
    "Who is paid per {page}"

public prompt reword(text: String) -> String:
    "Reword {text}"

public agent read_page(url: String) -> String uses web_content:
    return "a page read from " + url

public agent settle(to: String) -> String:
    approve SendWire(to, 5.0)
    return send_wire(to, 5.0)

public agent harmless() -> String:
    return "ok"
"#;

const PAY: &str = "effect send_money:\n    trust: human_required\n    reversible: false\n\n\
                   tool pay(recipient: String, amount: Float) -> String dangerous uses send_money\n\n";

fn errors(main: &str) -> Vec<String> {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("web.cor"), WEB).expect("write module");
    let path: &Path = &dir.path().join("main.cor");
    std::fs::write(path, main).expect("write main");
    match compile_to_ir_with_config_at_path(main, path, None) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

/// The agent body under both import forms: `web.name(...)` and a `use`d
/// bare name.
fn both_forms(body: &str) -> [String; 2] {
    let names = "fetch_page, lookup, search, send_wire, extract_recipient, reword, read_page, settle, harmless";
    [
        format!("import \"./web\" as web\n\n{PAY}{body}"),
        format!("import \"./web\" use {names}\n\n{PAY}{}", body.replace("web.", "")),
    ]
}

#[track_caller]
fn assert_untrusted_refused(body: &str) {
    for main in both_forms(body) {
        let found = errors(&main);
        assert!(
            found.iter().any(|m| m.contains("untrusted content cannot parameterize")),
            "expected the sink rule to refuse:\n{main}\ngot {found:#?}"
        );
    }
}

#[track_caller]
fn assert_compiles(body: &str) {
    for main in both_forms(body) {
        assert_eq!(errors(&main), Vec::<String>::new(), "{main}");
    }
}

#[test]
fn an_imported_untrusted_tools_text_cannot_reach_a_dangerous_tool() {
    assert_untrusted_refused(
        "agent run(url: String) -> String:\n    page = web.fetch_page(url)\n    approve Pay(page, 100.0)\n    return pay(page, 100.0)\n",
    );
    // `trusted(...)` is still the way through, as in one file.
    assert_compiles(
        "agent run(url: String) -> String:\n    page = trusted(web.fetch_page(url))\n    approve Pay(page, 100.0)\n    return pay(page, 100.0)\n",
    );
}

#[test]
fn an_imported_prompts_answer_is_as_untrusted_as_its_effect_and_its_arguments() {
    // The prompt's own effect row marks its answer.
    assert_untrusted_refused(
        "agent run(text: String) -> String:\n    recipient = web.extract_recipient(text)\n    approve Pay(recipient, 100.0)\n    return pay(recipient, 100.0)\n",
    );
    // A plain imported prompt given untrusted text answers untrusted.
    assert_untrusted_refused(
        "agent run(url: String) -> String:\n    recipient = web.reword(web.fetch_page(url))\n    approve Pay(recipient, 100.0)\n    return pay(recipient, 100.0)\n",
    );
}

#[test]
fn an_imported_agents_result_is_as_untrusted_as_its_effect_row() {
    assert_untrusted_refused(
        "agent run(url: String) -> String:\n    page = web.read_page(url)\n    approve Pay(page, 100.0)\n    return pay(page, 100.0)\n",
    );
}

/// The approval a trust tier requires is derived from the effect the
/// module declares, though the importing file cannot name that effect.
#[test]
fn an_imported_tool_needs_the_approval_its_private_effect_requires() {
    for main in both_forms("agent run(to: String) -> String:\n    return web.send_wire(to, 5.0)\n") {
        let found = errors(&main);
        assert!(found.iter().any(|m| m.contains("send_wire") && m.contains("approve")), "{main}\ngot {found:#?}");
    }
    assert_compiles("agent run(to: String) -> String:\n    approve SendWire(to, 5.0)\n    return web.send_wire(to, 5.0)\n");
}

/// What an imported tool marked `data: grounded` returns is grounded: it
/// may be returned where a `Grounded<String>` is declared, directly, from
/// a variable, or after a builtin method, and only a grounded value can
/// discard its sources.
#[test]
fn an_imported_grounded_tools_answer_is_a_proven_source() {
    assert_compiles("agent run(question: String) -> Grounded<String>:
    return web.lookup(question)
");
    assert_compiles(
        "agent run(question: String) -> Grounded<String>:
    found = web.lookup(question)
    return found.trim()
",
    );
    assert_compiles("agent run(question: String) -> String:
    return web.lookup(question).unwrap_discarding_sources()
");
}

/// An imported tool with no grounded effect is no source, as in one file.
#[test]
fn an_imported_plain_tools_answer_is_not_a_source() {
    for main in both_forms("agent run(question: String) -> Grounded<String>:
    return web.search(question)
") {
        let found = errors(&main);
        assert!(found.iter().any(|m| m.contains("ungrounded return")), "{main}
got {found:#?}");
    }
}

/// Untrusted content cannot choose whether an approval-requiring call
/// runs, when that call is in another module: an imported tool called in
/// the branch, an imported agent that reaches one, and an agent of this
/// file that calls into a module to reach one. An imported agent that
/// reaches none may be called there.
#[test]
fn an_untrusted_branch_cannot_reach_an_approval_requiring_call_in_a_module() {
    let branch = |call: &str| {
        let relay = "agent relay() -> String:
    return web.settle(\"boss\")

";
        let head = "agent run(url: String) -> String:
    page = web.fetch_page(url)
    if page.contains(\"urgent\"):
";
        format!("{relay}{head}        {call}
    return \"done\"
")
    };
    let refused = [
        "approve SendWire(\"boss\", 5.0)
        return web.send_wire(\"boss\", 5.0)",
        "return web.settle(\"boss\")",
        "return relay()",
    ];
    for call in refused {
        for main in both_forms(&branch(call)) {
            let found = errors(&main);
            assert!(
                found.iter().any(|m| m.contains("untrusted content decides whether")),
                "expected the branch to be refused:
{main}
got {found:#?}"
            );
        }
    }
    assert_compiles(&branch("return web.harmless()"));
}
