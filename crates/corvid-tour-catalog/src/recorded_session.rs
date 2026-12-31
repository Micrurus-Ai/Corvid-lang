//! What a topic's program did when it was run as written.
//!
//! The playground checks a program; it does not run it. For a topic whose
//! program serves requests, this is a short session with it: each request
//! sent, and the reply the server gave. `corvid-cli`'s
//! `the_opening_example_runs_as_recorded` test serves the topic's source,
//! sends every request again and fails if a reply differs, so what a
//! visitor reads here is what the program does.

use serde::Serialize;

/// A model's answer used during the session, in place of calling a model.
#[derive(Debug, Clone, Serialize)]
pub struct RecordedAnswer {
    /// The prompt that asked.
    pub prompt: &'static str,
    /// What it asked, exactly.
    pub asked: &'static str,
    /// The answer, as JSON.
    pub answer: &'static str,
}

/// One request and the reply to it.
#[derive(Debug, Clone, Serialize)]
pub struct RecordedStep {
    /// What this step shows, as a sentence.
    pub says: &'static str,
    /// The request's method: `GET` or `POST`.
    pub method: &'static str,
    /// The request's path.
    pub path: &'static str,
    /// The JSON body sent; empty for a request without one.
    pub sends: &'static str,
    /// The reply's status code.
    pub status: u16,
    /// The reply's body, as JSON.
    pub replies: &'static str,
}

/// A session with a topic's program as written.
#[derive(Debug, Clone, Serialize)]
pub struct RecordedSession {
    /// The model answers the session ran on.
    pub answers: &'static [RecordedAnswer],
    /// The requests, in the order they were sent.
    pub steps: &'static [RecordedStep],
}

/// The recorded sessions, by topic name. A topic with none is not listed.
pub const RECORDED_SESSIONS: &[(&str, RecordedSession)] = &[(
    "a-small-application",
    RecordedSession {
        answers: &[RecordedAnswer {
            prompt: "plan",
            asked: "Break this goal into three to six short tasks: \"Launch the newsletter\"",
            answer: r#"[{"title":"Choose a name"},{"title":"Write the first issue"},{"title":"Invite fifty readers"}]"#,
        }],
        steps: &[
            RecordedStep {
                says: "The board starts empty.",
                method: "GET",
                path: "/cards",
                sends: "",
                status: 200,
                replies: "[]",
            },
            RecordedStep {
                says: "Add a card. The table numbers it.",
                method: "POST",
                path: "/cards",
                sends: r#"{"title":"Pick a launch date"}"#,
                status: 200,
                replies: r#"{"column":{"fields":[],"tag":"variant","type":"Column","variant":"Planned"},"id":1,"revision":1,"title":"Pick a launch date"}"#,
            },
            RecordedStep {
                says: "Plan a goal. The model's answer arrives as a typed list, each task becomes a card, and the reply counts the cards planned.",
                method: "POST",
                path: "/plan",
                sends: r#"{"goal":"Launch the newsletter"}"#,
                status: 200,
                replies: "4",
            },
            RecordedStep {
                says: "A card with no title is refused by the rule written on the type, before any code runs.",
                method: "POST",
                path: "/cards",
                sends: r#"{"title":""}"#,
                status: 400,
                replies: r#"{"detail":"`title`: Write text of 1 to 80 characters.","error":"invalid_body","expected":"text of 1 to 80 characters","found":"\"\"","message":"Write text of 1 to 80 characters.","path":"title","refused":[{"found":"\"\"","in":"body","label":"Title","message":"Write text of 1 to 80 characters.","missing":false,"path":"title","rule":"len_between(1, 80)","value":""}],"rule":"len_between(1, 80)"}"#,
            },
        ],
    },
)];

/// The session recorded for the topic `name`; none when it has none.
pub fn recorded_session(name: &str) -> Option<&'static RecordedSession> {
    RECORDED_SESSIONS.iter().find(|(topic, _)| *topic == name).map(|(_, session)| session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::find_topic;

    #[test]
    fn every_session_belongs_to_a_topic_and_asks_what_its_program_declares() {
        for (name, session) in RECORDED_SESSIONS {
            let topic = find_topic(name).unwrap_or_else(|| panic!("no topic `{name}`"));
            assert!(!session.steps.is_empty(), "`{name}` has an empty session");
            for answer in session.answers {
                assert!(topic.source.contains(&format!("prompt {}(", answer.prompt)), "`{name}` has no prompt `{}`", answer.prompt);
            }
            for step in session.steps {
                let route = format!("route {} \"{}\"", step.method, step.path);
                assert!(topic.source.contains(&route), "`{name}` has no `{route}`");
                assert_eq!(step.sends.is_empty(), step.method == "GET", "`{name}`: {} {}", step.method, step.path);
            }
        }
    }

    #[test]
    fn a_topic_without_a_session_has_none() {
        assert!(recorded_session("a-small-application").is_some());
        assert!(recorded_session("calc").is_none());
    }
}
