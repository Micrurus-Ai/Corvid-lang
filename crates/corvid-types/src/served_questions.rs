//! Code that runs where no person is at a terminal cannot ask one
//! (`docs/proposals/a-served-action-cannot-ask-a-terminal.md`).
//!
//! `ask` and `choose` put a question to the person at the terminal that ran
//! the program. An action, a route and a scheduled job run on a server or a
//! job worker: a request's caller is at a page or a client, and a job has no
//! one waiting on it. Each that can reach a question, through any agent it
//! calls in this file or in a module it imports, is refused when it is
//! checked, naming the way there, instead of failing when it is reached.
//! `corvid run`'s `main` and the agents only it calls may still ask.
//!
//! What can be reached is the effect analyzer's answer
//! (`effects::person_question_in_block`), not a walk of its own.

use crate::effects::{person_question_in_agent, person_question_in_block, person_question_in_call, CostImports};
use crate::errors::{TypeError, TypeErrorKind};
use corvid_ast::Decl;
use corvid_resolve::Resolved;

pub(crate) fn check_served_person_questions(
    file: &corvid_ast::File,
    resolved: &Resolved,
    imports: Option<&CostImports<'_>>,
    methods: &crate::effects::MethodCalls,
) -> Vec<TypeError> {
    let mut errors = Vec::new();
    let mut refuse = |entry: String, served: bool, question: crate::effects::PersonQuestion, span| {
        errors.push(TypeError::new(
            TypeErrorKind::PersonQuestionWithNoOneToAnswer { entry, path: question.path(), served },
            span,
        ));
    };
    // An action a schedule runs is refused once, as the action; and an
    // agent scheduled twice, once.
    let mut named: std::collections::HashSet<&str> = file
        .decls
        .iter()
        .filter_map(|decl| match decl {
            Decl::Agent(agent) if agent.action.is_some() => Some(agent.name.name.as_str()),
            _ => None,
        })
        .collect();
    for decl in &file.decls {
        match decl {
            Decl::Agent(agent) if agent.action.is_some() => {
                if let Some(question) = person_question_in_agent(&agent.name.name, file, resolved, imports, methods) {
                    refuse(format!("action `{}`", agent.name.name), true, question, agent.name.span);
                }
            }
            Decl::Server(server) => {
                for route in &server.routes {
                    if let Some(question) = person_question_in_block(&route.body, file, resolved, imports, methods) {
                        refuse(format!("route `{} {}`", route.method.as_str(), route.path), true, question, route.span);
                    }
                }
            }
            Decl::Schedule(schedule) if named.insert(schedule.target.name.as_str()) => {
                // The call each run makes, so an agent a `use` name brings
                // in from another module is followed as one of this file is.
                if let Some(question) = person_question_in_call(&schedule.target_call(), file, resolved, imports, methods) {
                    refuse(format!("the scheduled job `{}`", schedule.target.name), false, question, schedule.target.span);
                }
            }
            _ => {}
        }
    }
    errors
}
