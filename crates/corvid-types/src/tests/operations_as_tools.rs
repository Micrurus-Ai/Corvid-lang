//! A connector's operation is a tool. What is refused of a call of a
//! `tool` is refused of a call of an operation with the same effects: each
//! program here is checked twice, with the one and with the other, and the
//! two answers are the same. The effect analysis looked for `tool`
//! declarations only, so `@reversible` and the confidence gate let an
//! operation through.

use super::check;

const EFFECTS: &str = "effect sure_sending:
    trust: autonomous_if_confident(0.9)

effect sending:
    trust: human_required

effect lasting:
    reversible: false
    trust: human_required
    cost: $1.00

effect guess:
    confidence: 0.4

prompt amount(said: String) -> Int uses guess:
    \"How much is asked for in {said}?\"

";

const TOOLS: &str = "tool pay(cents: Int) -> String uses sure_sending
tool send(cents: Int) -> String uses sending
tool drop(cents: Int) -> String dangerous uses lasting

";

const OPERATIONS: &str = "connector bank:
    base_url: \"https://bank.example\"
    timeout: 10s
    redirects: never
    modes: [real]
    published: no
    operation pay(cents: Int) -> String uses sure_sending:
        GET \"/pay/{cents}\"
    operation send(cents: Int) -> String uses sending:
        GET \"/send/{cents}\"
    operation drop(cents: Int) -> String dangerous uses lasting:
        GET \"/drop/{cents}\"

";

/// The refusals of `body`, by code and message, with `declared` before it.
fn refusals(declared: &str, body: &str) -> Vec<(&'static str, String)> {
    check(&format!("{EFFECTS}{declared}{body}")).errors.iter().map(|e| (e.kind.code(), e.kind.message())).collect()
}

#[test]
fn what_is_refused_of_a_tool_is_refused_of_an_operation() {
    for (code, body) in [
        ("E0250", "@reversible\nagent main() -> String:\n    approve Drop(3)\n    return drop(3)\n"),
        ("E0250", "@trust(autonomous)\nagent main() -> String:\n    approve Send(3)\n    return send(3)\n"),
        ("E0250", "@budget($0.10)\nagent main() -> String:\n    approve Drop(3)\n    return drop(3)\n"),
        // Through an agent the entry point calls.
        ("E0250", "agent inner() -> String:\n    approve Drop(3)\n    return drop(3)\n\n@reversible\nagent main() -> String:\n    return inner()\n"),
        ("E0264", "agent main(said: String) -> String:\n    n: Int = amount(said)\n    return pay(n)\n"),
        ("E0109", "agent main() -> String:\n    return send(3)\n"),
        ("E0101", "agent main() -> String:\n    return drop(3)\n"),
        // A mock with another signature, which crashed the compiler.
        ("E0208", "mock pay(cents: Int) -> Int:\n    return 1\n"),
    ] {
        let of_a_tool = refusals(TOOLS, body);
        assert!(of_a_tool.iter().any(|(found, _)| *found == code), "{body}\n{of_a_tool:#?}");
        assert_eq!(refusals(OPERATIONS, body), of_a_tool, "{body}");
    }
}

#[test]
fn what_is_allowed_of_a_tool_is_allowed_of_an_operation() {
    for body in [
        "@reversible\nagent main() -> String:\n    return pay(3)\n",
        "agent main(said: String) -> String:\n    return pay(amount(said))\n",
        "agent main() -> String:\n    approve Drop(3)\n    return drop(3)\n",
        "mock pay(cents: Int) -> String:\n    return \"paid\"\n",
    ] {
        for declared in [TOOLS, OPERATIONS] {
            assert_eq!(refusals(declared, body), [], "{body}");
        }
    }
}
