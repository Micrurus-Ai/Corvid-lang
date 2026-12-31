//! The environment variables that replace a part of a program with a
//! stand-in for a test, and the one decision of whether a run honours
//! them.
//!
//! A test switch is honoured only by a run that was made for tests. A run
//! that was not, and is started with one set, refuses to start and names
//! it: an operator who set the variable believes something about the
//! program that is not true, and a start that ignored it would leave them
//! believing it. A run that honours one says so as it starts, on standard
//! error, and nothing silences that line.
//!
//! The list of switches lives here once. Each command asks [`decide`] and
//! hands the [`Honoured`] it gets to the model wiring, the tool stand-ins
//! and the approver, which read no switch from the environment
//! themselves: a path that skipped the decision honours nothing.
//!
//! This module uses the standard library only, so a built server, which
//! is not linked against this crate, can have its template rendered from
//! [`SWITCHES`], [`REFUSAL_OPENS`] and the sentences below.

use std::fmt;

/// What a switch replaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Replaces {
    /// A model's or a tool's answer.
    Answer,
    /// A person's answer to an approval asked at the terminal.
    Approval,
    /// How often a server does something on a clock, made short so a test
    /// sees it without waiting: honoured where the stand-ins are.
    Pace,
}

/// The value that turns a switch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnWhen {
    /// Exactly `1`.
    One,
    /// Any text: the value is the list the switch works from.
    AnyText,
}

/// One test switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Switch {
    /// The variable's name.
    pub name: &'static str,
    /// What it does, as the refusal says it: a sentence that begins "It".
    pub refusal_says: &'static str,
    /// What it does, as the start line says it.
    pub line_says: &'static str,
    pub replaces: Replaces,
    pub on_when: OnWhen,
}

/// The variable that makes a stand-in answer every model call. Its
/// `CORVID_TEST_MOCK_LLM_*` values are read only when it is on.
pub const MODEL_STAND_IN: &str = "CORVID_TEST_MOCK_LLM";
/// The variable that makes named tools answer from a list, as JSON:
/// `{"lookup": {"ok": true}, "next_id": [1, 2]}`.
pub const TOOL_ANSWERS: &str = "CORVID_TEST_MOCK_TOOLS";
/// The variable that makes named tools return a fixed number:
/// `lookup:42;count:7`.
pub const TOOL_NUMBERS: &str = "CORVID_TEST_MOCK_INT_TOOLS";
/// The variable that answers yes to every approval asked at the terminal.
pub const APPROVE_ALL: &str = "CORVID_APPROVE_AUTO";
/// The variable that makes a keyed action call that still runs say so
/// every so many milliseconds, in place of every minute
/// (`crate::answered_calls::STILL_RUNNING_EVERY`).
pub const STILL_RUNNING_EVERY: &str = "CORVID_TEST_STILL_RUNNING_EVERY_MS";

/// Every test switch, in the order a refusal and the start line name them.
pub const SWITCHES: &[Switch] = &[
    Switch {
        name: MODEL_STAND_IN,
        refusal_says: "It makes a stand-in answer every model call",
        line_says: "a stand-in answers every model call",
        replaces: Replaces::Answer,
        on_when: OnWhen::One,
    },
    Switch {
        name: TOOL_ANSWERS,
        refusal_says: "It makes the tools it names answer from a list",
        line_says: "the tools it names answer from a list",
        replaces: Replaces::Answer,
        on_when: OnWhen::AnyText,
    },
    Switch {
        name: TOOL_NUMBERS,
        refusal_says: "It makes the tools it names return a fixed number",
        line_says: "the tools it names return a fixed number",
        replaces: Replaces::Answer,
        on_when: OnWhen::AnyText,
    },
    Switch {
        name: APPROVE_ALL,
        refusal_says: "It answers yes to every approval asked at the terminal",
        line_says: "every approval asked at the terminal is answered yes",
        replaces: Replaces::Approval,
        on_when: OnWhen::One,
    },
    Switch {
        name: STILL_RUNNING_EVERY,
        refusal_says: "It makes a keyed action call that still runs say so every so many milliseconds, in place of every minute",
        line_says: "a keyed action call that still runs says so every so many milliseconds, in place of every minute",
        replaces: Replaces::Pace,
        on_when: OnWhen::AnyText,
    },
];

impl Switch {
    /// Whether `value` turns this switch on. A switch that is unset, empty
    /// or, for the two that take `1`, holds anything else is not set.
    pub fn is_on(&self, value: Option<&str>) -> bool {
        match (self.on_when, value) {
            (_, None) => false,
            (OnWhen::One, Some(value)) => value == "1",
            (OnWhen::AnyText, Some(value)) => !value.trim().is_empty(),
        }
    }
}

/// What a run does with `CORVID_APPROVE_AUTO`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Approval {
    /// The run was asked for as a test run: the variable is honoured.
    Honoured,
    /// The run was not: started with the variable set, it refuses.
    Refused,
    /// The run never asks a terminal, and its source declares its
    /// approvals (`corvid test`): the variable is neither honoured nor
    /// refused.
    NotRead,
}

/// What a run was made for: whether it may honour the stand-ins, what it
/// does with the approval, and the words its refusal uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeFor {
    /// Whether the model and tool stand-ins are honoured. When not, a run
    /// started with one set refuses.
    pub stand_ins: bool,
    pub approval: Approval,
    /// What refuses to start: `program`, `server` or `worker`.
    pub what: &'static str,
    /// Who does read the switch, as the refusal says it after "and":
    /// "only a program built for tests reads it", or, for a replay, "a
    /// replay never reads it". It names the kind of run that refuses, so
    /// the sentence is true of it.
    pub who_reads: &'static str,
    /// What to do other than remove the setting, as the refusal ends:
    /// "build with `corvid build --for-tests`". `None` when the run has
    /// no test form.
    pub instead: Option<String>,
}

/// Who reads a switch that `corvid run`, `corvid act` or `corvid test`
/// refuses.
const RUN_READS: &str = "only a run started for tests reads it";

impl MadeFor {
    /// A built program or library, by the mark its build put in it.
    pub fn built_program(built_for_tests: bool) -> Self {
        Self::all_or_nothing(built_for_tests, "program", "only a program built for tests reads it", "build with `corvid build --for-tests`".to_string())
    }

    /// A built server, by the mark its build put in it. What refuses is a
    /// server, and what reads the switch is a program built for tests, so
    /// the remedy is the build's flag.
    pub fn built_server(built_for_tests: bool) -> Self {
        Self { what: "server", ..Self::built_program(built_for_tests) }
    }

    /// `corvid serve`, by its `--for-tests` flag.
    pub fn serve(for_tests: bool) -> Self {
        Self::all_or_nothing(for_tests, "server", "only a server started for tests reads it", "start with `corvid serve --for-tests`".to_string())
    }

    /// A worker that runs durable jobs, started by `command` (`corvid
    /// jobs run`), by its `--for-tests` flag.
    pub fn worker(command: &str, for_tests: bool) -> Self {
        Self::all_or_nothing(for_tests, "worker", "only a worker started for tests reads it", format!("start with `{command} --for-tests`"))
    }

    /// `corvid run` or `corvid act`, named by `command`: a developer's
    /// source at a developer's terminal, so the stand-ins are honoured,
    /// and the approval only when the command was given `--for-tests`.
    pub fn developer_command(command: &str, for_tests: bool) -> Self {
        Self {
            stand_ins: true,
            approval: if for_tests { Approval::Honoured } else { Approval::Refused },
            what: "program",
            who_reads: RUN_READS,
            instead: Some(format!("start with `{command} --for-tests`")),
        }
    }

    /// A replay of a recorded run: the stand-ins are honoured, the
    /// approval never.
    pub fn replay() -> Self {
        Self { stand_ins: true, approval: Approval::Refused, what: "program", who_reads: "a replay never reads it", instead: None }
    }

    /// `corvid test` and `corvid eval`: the stand-ins are honoured, and
    /// approvals are declared in the test's source, so the variable is
    /// not read.
    pub fn test_command() -> Self {
        Self { stand_ins: true, approval: Approval::NotRead, what: "program", who_reads: RUN_READS, instead: None }
    }

    fn all_or_nothing(for_tests: bool, what: &'static str, who_reads: &'static str, instead: String) -> Self {
        Self {
            stand_ins: for_tests,
            approval: if for_tests { Approval::Honoured } else { Approval::Refused },
            what,
            who_reads,
            instead: Some(instead),
        }
    }
}

/// The switches a run honours. Only [`decide`] makes one with a switch
/// on; [`Honoured::none`] is a run that honours nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Honoured {
    model_stand_in: bool,
    tool_answers: Option<String>,
    tool_numbers: Option<String>,
    approve_all: bool,
    still_running_every: Option<String>,
}

impl Honoured {
    /// A run that honours no test switch.
    pub fn none() -> Self {
        Self::default()
    }

    /// Whether a stand-in answers every model call.
    pub fn model_stand_in(&self) -> bool {
        self.model_stand_in
    }

    /// The list named tools answer from, as the variable holds it.
    pub fn tool_answers(&self) -> Option<&str> {
        self.tool_answers.as_deref()
    }

    /// The fixed number each named tool returns. An entry that cannot be
    /// read is said on standard error and left out.
    pub fn tool_numbers(&self) -> Vec<(String, i64)> {
        self.tool_numbers.as_deref().map(fixed_numbers).unwrap_or_default()
    }

    /// Whether every approval asked at the terminal is answered yes.
    pub fn approves_all(&self) -> bool {
        self.approve_all
    }

    /// How often a keyed action call that still runs says so, when the
    /// run was told: a whole number of milliseconds above zero. A value
    /// that is not one is said on standard error, and the call says so
    /// every minute.
    pub fn still_running_every(&self) -> Option<std::time::Duration> {
        let said = self.still_running_every.as_deref()?.trim();
        match said.parse::<u64>() {
            Ok(milliseconds) if milliseconds > 0 => Some(std::time::Duration::from_millis(milliseconds)),
            _ => {
                say!("corvid: {STILL_RUNNING_EVERY} is `{said}`, not a whole number of milliseconds above zero, so a call that still runs says so every minute");
                None
            }
        }
    }

    /// Whether any switch is honoured.
    pub fn any(&self) -> bool {
        self.model_stand_in || self.tool_answers.is_some() || self.tool_numbers.is_some() || self.approve_all || self.still_running_every.is_some()
    }

    fn honours(&self, switch: &Switch) -> bool {
        match switch.name {
            MODEL_STAND_IN => self.model_stand_in,
            TOOL_ANSWERS => self.tool_answers.is_some(),
            TOOL_NUMBERS => self.tool_numbers.is_some(),
            APPROVE_ALL => self.approve_all,
            STILL_RUNNING_EVERY => self.still_running_every.is_some(),
            _ => false,
        }
    }

    /// The line a run that honours a switch says as it starts. `None`
    /// when it honours none.
    pub fn line(&self) -> Option<String> {
        let on: Vec<String> = SWITCHES
            .iter()
            .filter(|switch| self.honours(switch))
            .map(|switch| format!("{} ({})", switch.name, switch.line_says))
            .collect();
        (!on.is_empty()).then(|| format!("corvid: test switches are on: {}. Not for production.", on.join(", ")))
    }

    /// Say [`Honoured::line`] on standard error, once for this process
    /// however many runtimes it builds. A run that honours nothing says
    /// nothing.
    pub fn say_line_once(&self) {
        static SAID: std::sync::Once = std::sync::Once::new();
        if let Some(line) = self.line() {
            SAID.call_once(|| say!("{line}"));
        }
    }
}

/// The refusal's first line, for `what` (`program`, `server`, `worker`).
/// A built program says it after `corvid: `.
pub fn refusal_opens(what: &str) -> String {
    format!("this {what} cannot start with a test switch set:")
}

/// A run's refusal to start with a test switch set: its first line, and
/// one line for each switch it was started with and does not honour. No
/// line shows a switch's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub opens: String,
    pub lines: Vec<String>,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.opens)?;
        for line in &self.lines {
            write!(f, "\n  {line}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Refusal {}

/// The line that refuses `switch` in a run made for `made_for`: what the
/// switch does, who does read it, and what to do. Each part is true of the
/// kind of run that says it.
pub fn refusal_line(switch: &Switch, made_for: &MadeFor) -> String {
    let proceed = match made_for.instead.as_deref() {
        Some(instead) => format!("Remove the setting, or {instead}."),
        None => "Remove the setting.".to_string(),
    };
    format!("`{}` is set. {}, and {}. {proceed}", switch.name, switch.refusal_says, made_for.who_reads)
}

/// Decide, from this process's environment, which switches a run made
/// for `made_for` honours, or refuse to start.
pub fn decide(made_for: &MadeFor) -> Result<Honoured, Refusal> {
    decide_from(made_for, |name| std::env::var(name).ok())
}

/// [`decide`] for settings read some other way.
pub fn decide_from(made_for: &MadeFor, read: impl Fn(&str) -> Option<String>) -> Result<Honoured, Refusal> {
    let mut honoured = Honoured::none();
    let mut refused = Vec::new();
    for switch in SWITCHES {
        let value = read(switch.name);
        if !switch.is_on(value.as_deref()) {
            continue;
        }
        let honour = match switch.replaces {
            Replaces::Answer | Replaces::Pace => made_for.stand_ins,
            Replaces::Approval => match made_for.approval {
                Approval::Honoured => true,
                Approval::Refused => false,
                Approval::NotRead => continue,
            },
        };
        if !honour {
            refused.push(refusal_line(switch, made_for));
            continue;
        }
        match switch.name {
            MODEL_STAND_IN => honoured.model_stand_in = true,
            TOOL_ANSWERS => honoured.tool_answers = value,
            TOOL_NUMBERS => honoured.tool_numbers = value,
            APPROVE_ALL => honoured.approve_all = true,
            STILL_RUNNING_EVERY => honoured.still_running_every = value,
            _ => {}
        }
    }
    if refused.is_empty() {
        Ok(honoured)
    } else {
        Err(Refusal { opens: refusal_opens(made_for.what), lines: refused })
    }
}

/// Read `name1:value1;name2:value2` into each tool's fixed number. An
/// entry that is not `name:value`, or whose value is not a whole number,
/// is said on standard error and left out.
pub fn fixed_numbers(list: &str) -> Vec<(String, i64)> {
    let mut numbers = Vec::new();
    for pair in list.split(';') {
        let pair = pair.trim();
        if pair.is_empty() {
            continue;
        }
        let Some((name, value)) = pair.split_once(':') else {
            say!("corvid: malformed {TOOL_NUMBERS} entry `{pair}` (expected `name:value`); skipping");
            continue;
        };
        let Ok(number) = value.trim().parse::<i64>() else {
            say!("corvid: {TOOL_NUMBERS} value `{value}` for `{name}` isn't a valid i64; skipping");
            continue;
        };
        numbers.push((name.trim().to_string(), number));
    }
    numbers
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |name| pairs.iter().find(|(set, _)| *set == name).map(|(_, value)| value.to_string())
    }

    const ALL_ON: &[(&str, &str)] = &[
        (MODEL_STAND_IN, "1"),
        (TOOL_ANSWERS, "{\"lookup\": 1}"),
        (TOOL_NUMBERS, "lookup:42"),
        (APPROVE_ALL, "1"),
        (STILL_RUNNING_EVERY, "200"),
    ];

    #[test]
    fn a_run_with_no_switch_set_honours_nothing_and_says_nothing() {
        for made_for in [MadeFor::built_program(false), MadeFor::built_program(true), MadeFor::serve(false), MadeFor::serve(true), MadeFor::developer_command("corvid run", false), MadeFor::replay(), MadeFor::test_command()] {
            let honoured = decide_from(&made_for, |_| None).expect("nothing is set, so nothing is refused");
            assert_eq!(honoured, Honoured::none());
            assert!(!honoured.any());
            assert_eq!(honoured.line(), None);
        }
    }

    #[test]
    fn a_program_not_built_for_tests_refuses_each_switch_in_the_proposals_words() {
        let refusal = decide_from(&MadeFor::built_program(false), set(&[(MODEL_STAND_IN, "1"), (APPROVE_ALL, "1")])).unwrap_err();
        assert_eq!(
            format!("corvid: {refusal}"),
            "corvid: this program cannot start with a test switch set:\n  `CORVID_TEST_MOCK_LLM` is set. It makes a stand-in answer every model call, and only a program built for tests reads it. Remove the setting, or build with `corvid build --for-tests`.\n  `CORVID_APPROVE_AUTO` is set. It answers yes to every approval asked at the terminal, and only a program built for tests reads it. Remove the setting, or build with `corvid build --for-tests`."
        );
    }

    #[test]
    fn a_run_not_made_for_tests_refuses_every_switch_and_names_each() {
        for (made_for, opens, ends) in [
            (MadeFor::built_program(false), "this program cannot start with a test switch set:", "and only a program built for tests reads it. Remove the setting, or build with `corvid build --for-tests`."),
            (MadeFor::serve(false), "this server cannot start with a test switch set:", "and only a server started for tests reads it. Remove the setting, or start with `corvid serve --for-tests`."),
            (MadeFor::worker("corvid jobs run", false), "this worker cannot start with a test switch set:", "and only a worker started for tests reads it. Remove the setting, or start with `corvid jobs run --for-tests`."),
        ] {
            let refusal = decide_from(&made_for, set(ALL_ON)).unwrap_err();
            assert_eq!(refusal.opens, opens);
            assert_eq!(refusal.lines.len(), SWITCHES.len());
            for (switch, line) in SWITCHES.iter().zip(&refusal.lines) {
                assert!(line.starts_with(&format!("`{}` is set. It ", switch.name)), "{line}");
                assert!(line.ends_with(ends), "{line}");
            }
        }
    }

    #[test]
    fn a_refusal_never_shows_a_switchs_value() {
        let refusal = decide_from(&MadeFor::serve(false), set(&[(TOOL_ANSWERS, "{\"lookup\": \"a-secret-answer\"}")])).unwrap_err();
        assert!(!refusal.to_string().contains("a-secret-answer"), "{refusal}");
    }

    #[test]
    fn a_run_made_for_tests_honours_every_switch_and_says_the_line() {
        for made_for in [MadeFor::built_program(true), MadeFor::serve(true), MadeFor::worker("corvid jobs run", true), MadeFor::developer_command("corvid run", true)] {
            let honoured = decide_from(&made_for, set(ALL_ON)).expect("made for tests");
            assert!(honoured.model_stand_in());
            assert_eq!(honoured.tool_answers(), Some("{\"lookup\": 1}"));
            assert_eq!(honoured.tool_numbers(), vec![("lookup".to_string(), 42)]);
            assert!(honoured.approves_all());
            assert_eq!(honoured.still_running_every(), Some(std::time::Duration::from_millis(200)));
            assert_eq!(
                honoured.line().as_deref(),
                Some("corvid: test switches are on: CORVID_TEST_MOCK_LLM (a stand-in answers every model call), CORVID_TEST_MOCK_TOOLS (the tools it names answer from a list), CORVID_TEST_MOCK_INT_TOOLS (the tools it names return a fixed number), CORVID_APPROVE_AUTO (every approval asked at the terminal is answered yes), CORVID_TEST_STILL_RUNNING_EVERY_MS (a keyed action call that still runs says so every so many milliseconds, in place of every minute). Not for production.")
            );
        }
    }

    #[test]
    fn the_line_names_only_what_is_on_in_the_proposals_words() {
        let honoured = decide_from(&MadeFor::built_program(true), set(&[(MODEL_STAND_IN, "1"), (APPROVE_ALL, "1")])).unwrap();
        assert_eq!(
            honoured.line().as_deref(),
            Some("corvid: test switches are on: CORVID_TEST_MOCK_LLM (a stand-in answers every model call), CORVID_APPROVE_AUTO (every approval asked at the terminal is answered yes). Not for production.")
        );
    }

    #[test]
    fn a_developers_command_honours_a_stand_in_and_refuses_the_approval_without_the_flag() {
        let stand_ins: &[(&str, &str)] = &[(MODEL_STAND_IN, "1"), (TOOL_ANSWERS, "{}"), (TOOL_NUMBERS, "a:1")];
        let honoured = decide_from(&MadeFor::developer_command("corvid run", false), set(stand_ins)).expect("stand-ins need no flag");
        assert!(honoured.model_stand_in() && honoured.tool_answers().is_some() && !honoured.approves_all());
        assert!(honoured.line().is_some());

        let refusal = decide_from(&MadeFor::developer_command("corvid act", false), set(ALL_ON)).unwrap_err();
        assert_eq!(
            refusal.to_string(),
            "this program cannot start with a test switch set:\n  `CORVID_APPROVE_AUTO` is set. It answers yes to every approval asked at the terminal, and only a run started for tests reads it. Remove the setting, or start with `corvid act --for-tests`."
        );
    }

    #[test]
    fn a_replay_honours_a_stand_in_and_never_the_approval() {
        assert!(decide_from(&MadeFor::replay(), set(&[(MODEL_STAND_IN, "1")])).unwrap().model_stand_in());
        let refusal = decide_from(&MadeFor::replay(), set(ALL_ON)).unwrap_err();
        assert_eq!(refusal.lines, vec!["`CORVID_APPROVE_AUTO` is set. It answers yes to every approval asked at the terminal, and a replay never reads it. Remove the setting.".to_string()]);
    }

    #[test]
    fn a_test_command_honours_the_stand_ins_and_does_not_read_the_approval() {
        let honoured = decide_from(&MadeFor::test_command(), set(ALL_ON)).expect("`corvid test` refuses no switch");
        assert!(honoured.model_stand_in());
        assert!(!honoured.approves_all());
        assert!(!honoured.line().unwrap().contains(APPROVE_ALL));
    }

    #[test]
    fn a_switch_that_is_off_is_not_set() {
        // `0`, an empty value and, for the two that take `1`, any other
        // text turn nothing on, so they are neither honoured nor refused.
        for off in ["0", "", "  ", "true", "yes"] {
            let read = move |name: &str| matches!(name, MODEL_STAND_IN | APPROVE_ALL).then(|| off.to_string());
            assert_eq!(decide_from(&MadeFor::built_program(false), read), Ok(Honoured::none()), "{off:?}");
        }
        for off in ["", "  "] {
            let read = move |name: &str| matches!(name, TOOL_ANSWERS | TOOL_NUMBERS).then(|| off.to_string());
            assert_eq!(decide_from(&MadeFor::serve(false), read), Ok(Honoured::none()), "{off:?}");
        }
        // Any other text in a tool list is a list.
        assert!(decide_from(&MadeFor::serve(false), set(&[(TOOL_NUMBERS, "0")])).is_err());
    }

    #[test]
    fn the_models_own_values_are_not_switches() {
        // `CORVID_TEST_MOCK_LLM_REPLIES` and the rest are read only by the
        // stand-in, so alone they turn nothing on and are not refused.
        let read = |name: &str| name.starts_with("CORVID_TEST_MOCK_LLM_").then(|| "{}".to_string());
        assert_eq!(decide_from(&MadeFor::built_program(false), read), Ok(Honoured::none()));
    }

    #[test]
    fn a_fixed_number_list_leaves_out_what_it_cannot_read() {
        assert_eq!(fixed_numbers("a:1; b : -2 ;;c;d:x"), vec![("a".to_string(), 1), ("b".to_string(), -2)]);
    }

    #[test]
    fn every_switch_says_what_it_does_in_both_places() {
        for switch in SWITCHES {
            assert!(switch.refusal_says.starts_with("It "), "{}", switch.name);
            assert!(!switch.refusal_says.ends_with('.') && !switch.line_says.ends_with('.'), "{}", switch.name);
        }
    }
}
