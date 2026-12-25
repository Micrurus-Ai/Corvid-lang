//! An action, a route or a scheduled job that can reach `ask` or `choose`
//! is refused when it is checked (E0747), naming the way to the question;
//! `main`, and an agent only a terminal run calls, may still ask
//! (`docs/proposals/a-served-action-cannot-ask-a-terminal.md`).

use super::check;
use crate::errors::TypeErrorKind;

/// Each E0747 `src` gives, as its message and its help.
fn refused(src: &str) -> Vec<(String, String)> {
    check(src)
        .errors
        .iter()
        .filter(|error| matches!(error.kind, TypeErrorKind::PersonQuestionWithNoOneToAnswer { .. }))
        .map(|error| (error.kind.message(), error.kind.hint().unwrap_or_default()))
        .collect()
}

fn messages(src: &str) -> Vec<String> {
    refused(src).into_iter().map(|(message, _)| message).collect()
}

const SERVED: &str = "a request's caller is at a page or a client, not at the server's terminal";

#[test]
fn an_action_that_asks_is_refused_naming_itself_and_what_to_do() {
    let found = refused(
        "action seats() -> Int requires anyone:\n    return ask(\"How many seats?\", Int)\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    let (message, help) = &found[0];
    assert_eq!(message, &format!("action `seats` asks a person at the terminal (`seats` → `ask`), and no one can answer: {SERVED}"));
    assert!(help.contains("take the answer as an input") && help.contains("`approve`") && help.contains("corvid run"), "{help}");
}

#[test]
fn the_way_through_the_agents_an_action_calls_is_named() {
    let src = "\
agent pick_team() -> String:
    return choose([\"north\", \"south\"])

agent route_ticket(text: String) -> String:
    return text + pick_team()

action sort_ticket(text: String) -> String requires anyone:
    return route_ticket(text)
";
    assert_eq!(
        messages(src),
        [format!("action `sort_ticket` asks a person at the terminal (`sort_ticket` → `route_ticket` → `pick_team` → `choose`), and no one can answer: {SERVED}")],
    );
}

#[test]
fn a_route_that_asks_is_refused() {
    let src = "\
agent confirm() -> String:
    return ask(\"Sure?\", String)

server app:
    route GET \"/confirm\" -> json String:
        return confirm()
";
    assert_eq!(
        messages(src),
        [format!("route `GET /confirm` asks a person at the terminal (`confirm` → `ask`), and no one can answer: {SERVED}")],
    );
}

#[test]
fn a_scheduled_job_that_asks_is_refused_with_its_own_reason() {
    let src = "\
agent nightly() -> Int:
    return ask(\"How many?\", Int)

schedule \"0 2 * * *\" zone \"UTC\" -> nightly():
    missed: skip
    retries: 0
";
    let found = refused(src);
    assert_eq!(found.len(), 1, "{found:?}");
    let (message, help) = &found[0];
    assert_eq!(message, "the scheduled job `nightly` asks a person at the terminal (`nightly` → `ask`), and no one can answer: a job has no person waiting on it");
    assert!(help.contains("`schedule` line") && !help.contains("approve"), "{help}");
}

#[test]
fn an_action_a_schedule_runs_is_refused_once() {
    let src = "\
action seats() -> Int requires anyone:
    return ask(\"How many seats?\", Int)

schedule \"0 2 * * *\" zone \"UTC\" -> seats():
    missed: skip
    retries: 0
";
    assert_eq!(messages(src).len(), 1, "{:?}", messages(src));
}

#[test]
fn main_and_the_agents_only_it_calls_may_still_ask() {
    let src = "\
public agent how_many() -> Int:
    return ask(\"How many?\", Int)

agent main() -> Int:
    colour = choose([\"red\", \"blue\"])
    return how_many()

action total(n: Int) -> Int requires anyone:
    return n + 1
";
    assert!(refused(src).is_empty(), "{:?}", refused(src));
}

#[test]
fn an_agent_of_ones_own_named_ask_is_not_a_question() {
    let src = "\
agent ask(q: String) -> String:
    return \"answered \" + q

action look_up(q: String) -> String requires anyone:
    return ask(q)
";
    assert!(refused(src).is_empty(), "{:?}", refused(src));
}

#[test]
fn agents_that_call_each_other_end_the_walk() {
    let src = "\
agent ping(n: Int) -> Int:
    if n > 0:
        return pong(n - 1)
    return 0

agent pong(n: Int) -> Int:
    return ping(n)

action bounce(n: Int) -> Int requires anyone:
    return ping(n)
";
    assert!(refused(src).is_empty(), "{:?}", refused(src));
    let asking = src.replace("    return 0\n", "    return ask(\"Last one?\", Int)\n");
    assert_eq!(
        messages(&asking),
        [format!("action `bounce` asks a person at the terminal (`bounce` → `ping` → `ask`), and no one can answer: {SERVED}")],
    );
}
