//! `timeout: 30s` or `timeout: none` (docs/proposals/a-request-time-limit-is-declared.md):
//! once on a server, as a route's first line, and among an action's first
//! lines. `timeout` is read that way only where a number of seconds or
//! `none` follows its `:`, so it stays an ordinary name elsewhere.

use corvid_ast::{Decl, RequestTimeout};
use corvid_syntax::{lex, parse_file};

fn parsed(source: &str) -> (Vec<Decl>, Vec<String>) {
    let tokens = lex(source).expect("the source lexes");
    let (file, errors) = parse_file(&tokens);
    (file.decls, errors.iter().map(|error| error.kind.to_string()).collect())
}

fn seconds(line: &Option<RequestTimeout>) -> Option<Option<u64>> {
    line.as_ref().map(|line| line.seconds)
}

#[test]
fn a_server_a_route_and_an_action_each_say_their_limit() {
    let (decls, errors) = parsed(
        "server shop:\n    timeout: 30s\n    route GET \"/stock\" -> json Int:\n        timeout: none\n        return 12\n    route GET \"/count\" -> json Int:\n        return 3\n\naction ping(n: Int) -> Int requires anyone:\n    assistants: confirm \"Ping.\"\n    timeout: 120s\n    return n\n",
    );
    assert!(errors.is_empty(), "{errors:#?}");
    let server = decls.iter().find_map(|decl| match decl {
        Decl::Server(server) => Some(server),
        _ => None,
    }).unwrap();
    assert_eq!(seconds(&server.timeout), Some(Some(30)));
    assert_eq!(seconds(&server.routes[0].timeout), Some(None));
    assert_eq!(seconds(&server.routes[1].timeout), None);
    assert_eq!(server.routes[0].body.stmts.len(), 1, "the line is not a statement of the body");
    let action = decls.iter().find_map(|decl| match decl {
        Decl::Agent(agent) => agent.action.as_ref(),
        _ => None,
    }).unwrap();
    assert_eq!(seconds(&action.timeout), Some(Some(120)));
    assert!(action.assistants.is_some());
}

#[test]
fn a_second_limit_in_one_place_is_refused() {
    let (_, errors) = parsed("server shop:\n    timeout: 30s\n    timeout: none\n    route GET \"/\" -> json Int:\n        return 1\n");
    assert!(errors.iter().any(|error| error.contains("at most one `timeout:` in a server")), "{errors:#?}");
    let (_, errors) = parsed("server shop:\n    route GET \"/\" -> json Int:\n        timeout: 5s\n        timeout: 6s\n        return 1\n");
    assert!(errors.iter().any(|error| error.contains("one `timeout:` line for the route")), "{errors:#?}");
    let (_, errors) = parsed("action ping(n: Int) -> Int requires anyone:\n    timeout: 5s\n    timeout: 6s\n    return n\n");
    assert!(errors.iter().any(|error| error.contains("one `timeout:` line for the action")), "{errors:#?}");
}

#[test]
fn a_limit_says_its_unit() {
    let (_, errors) = parsed("server shop:\n    timeout: 30\n    route GET \"/\" -> json Int:\n        return 1\n");
    assert!(errors.iter().any(|error| error.contains("the unit `s` after the timeout: `timeout: 30s`")), "{errors:#?}");
}
