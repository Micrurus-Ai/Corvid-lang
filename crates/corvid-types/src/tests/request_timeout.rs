//! A request's `timeout:` (docs/proposals/a-request-time-limit-is-declared.md,
//! market readiness item 412): on a server, as a route's first line and
//! among an action's first lines; a number of seconds from 1 to 3600 or
//! `none`; a server that declares none is warned about once, by name; an
//! action whose servers disagree must say its own.

use super::check;

fn codes(program: &str) -> (Vec<String>, Vec<String>) {
    let checked = check(program);
    (
        checked.errors.iter().map(|e| format!("{} {}", e.kind.code(), e.kind.message())).collect(),
        checked.warnings.iter().map(|w| format!("{} {}", w.kind.code(), w.kind.message())).collect(),
    )
}

fn shop(limit: &str, route_line: &str) -> String {
    format!(
        "traces: none\n\nserver shop:\n{limit}    route GET \"/stock\" -> json Int:\n{route_line}        return 12\n\naction ping(n: Int) -> Int requires anyone:\n    return n\n"
    )
}

#[test]
fn a_declared_limit_or_none_compiles_with_nothing_said() {
    for (limit, route_line) in [
        ("    timeout: 30s\n", ""),
        ("    timeout: none\n", ""),
        ("    timeout: 1s\n", "        timeout: 3600s\n"),
        ("    timeout: 30s\n", "        timeout: none\n"),
    ] {
        assert_eq!(codes(&shop(limit, route_line)), (vec![], vec![]), "{limit}{route_line}");
    }
}

#[test]
fn a_server_that_declares_no_limit_is_warned_once_by_name() {
    let (errors, warnings) = codes(&shop("", "        timeout: 5s\n"));
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(warnings, ["W0704 server `shop` sets no time limit for a request"]);
    assert!(crate::STOPS_COMPILING.contains(&"W0704"));
}

#[test]
fn seconds_outside_one_to_an_hour_are_refused_where_they_are_written() {
    let (errors, _) = codes(&shop("    timeout: 0s\n", "        timeout: 3601s\n"));
    assert_eq!(
        errors,
        [
            "E0750 server `shop`'s `timeout: 0s` is not from 1 to 3600 seconds",
            "E0750 route `GET /stock`'s `timeout: 3601s` is not from 1 to 3600 seconds",
        ]
    );
    let action = "traces: none\n\nserver shop:\n    timeout: 30s\n    route GET \"/stock\" -> json Int:\n        return 12\n\naction ping(n: Int) -> Int requires anyone:\n    timeout: 7200s\n    return n\n";
    assert_eq!(codes(action).0, ["E0750 action `ping`'s `timeout: 7200s` is not from 1 to 3600 seconds"]);
}

#[test]
fn an_action_answered_by_servers_that_disagree_says_its_own_limit() {
    let two = |action_line: &str| {
        format!(
            "traces: none\n\nserver shop:\n    timeout: 30s\n    route GET \"/a\" -> json Int:\n        return 1\n\nserver desk:\n    timeout: none\n    route GET \"/b\" -> json Int:\n        return 2\n\naction ping(n: Int) -> Int requires anyone:\n{action_line}    return n\n"
        )
    };
    assert_eq!(
        codes(&two("")).0,
        ["E0751 action `ping` is answered by servers `shop`, `desk`, which declare different `timeout:`s, and declares none of its own"]
    );
    assert_eq!(codes(&two("    timeout: 10s\n")), (vec![], vec![]));
}

/// One server with the line and one without: refused, since the limit
/// would depend on the server, and the message names the one without it.
#[test]
fn an_action_whose_other_server_declares_none_names_that_server() {
    let program = "traces: none\n\nserver shop:\n    timeout: 30s\n    route GET \"/a\" -> json Int:\n        return 1\n\nserver desk:\n    route GET \"/b\" -> json Int:\n        return 2\n\naction ping(n: Int) -> Int requires anyone:\n    return n\n";
    let checked = check(program);
    let refused: Vec<_> = checked.errors.iter().filter(|e| e.kind.code() == "E0751").collect();
    assert_eq!(refused.len(), 1, "{:?}", checked.errors);
    assert_eq!(
        refused[0].kind.message(),
        "action `ping` is answered by servers `shop`, `desk`; server `desk` declares no `timeout:` while another does, so its limit would depend on the server, and the action declares none of its own"
    );
    assert_eq!(
        refused[0].kind.hint().as_deref(),
        Some("add the `timeout:` line to server `desk`, the same as the other server's, or write the action's own limit among its first lines, such as `timeout: 30s`")
    );
}

#[test]
fn timeout_stays_an_ordinary_name_elsewhere() {
    let program = "traces: none\n\nserver shop:\n    timeout: 30s\n    route GET \"/stock\" -> json Int:\n        timeout: Int = 5\n        return timeout\n\nagent wait(timeout: Int) -> Int:\n    return timeout\n";
    assert_eq!(codes(program), (vec![], vec![]));
}
