//! A durable job's arguments as its executor reads them, and the outcomes
//! that refuse them or record its result. Every executor uses these: the
//! interpreter's (`corvid_vm::jobs`) and a compiled program's job runner
//! (native durable jobs), so a job is refused, and its result fingerprinted,
//! the same way on both tiers.

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::worker_pool::JobOutcome;

/// How long a refused job waits before the queue's next attempt.
const REFUSED_DELAY_MS: u64 = 1_000;

/// The positional arguments `payload` carries: the array itself, or the
/// one a queue schedule's fire envelope (`{"schedule_id",
/// "scheduled_fire_ms", "payload": [...]}`) wraps. The envelope's metadata
/// stays in the queue row for audit. Any other shape is the job's failure
/// (`PayloadShape`).
pub fn job_arguments(payload: &Value) -> Result<&[Value], JobOutcome> {
    let effective = match payload {
        Value::Object(fields) if fields.contains_key("schedule_id") && fields.contains_key("payload") => &fields["payload"],
        other => other,
    };
    match effective {
        Value::Array(items) => Ok(items),
        _ => Err(JobOutcome::Failure {
            failure_kind: "PayloadShape".to_string(),
            failure_fingerprint: "expected a JSON array of agent arguments (or a schedule-fire envelope wrapping one); got a different JSON shape"
                .to_string(),
            base_delay_ms: REFUSED_DELAY_MS,
        }),
    }
}

/// The failure kind of a job whose task is the bare name of agents of two
/// or more imported modules, and of no agent of the root file.
pub const TASK_AMBIGUOUS: &str = "AgentAmbiguous";

/// What a job of `task` gets when [`corvid_ir::job_target`] found no one
/// agent for it: `Skip` for a task no agent has, which the worker pool
/// dead-letters (`task_not_declared`); for a bare name of agents of two or
/// more modules, a failure naming each, since running either could be the
/// wrong one.
pub fn no_one_agent(task: &str, target: corvid_ir::JobTarget) -> JobOutcome {
    match target {
        corvid_ir::JobTarget::Ambiguous(names) => JobOutcome::Failure {
            failure_kind: TASK_AMBIGUOUS.to_string(),
            failure_fingerprint: format!(
                "`{task}` is an agent of more than one module ({}); enqueue the job by one of those names",
                names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ")
            ),
            base_delay_ms: REFUSED_DELAY_MS,
        },
        corvid_ir::JobTarget::Found(_) | corvid_ir::JobTarget::NotDeclared => JobOutcome::Skip,
    }
}

/// `agent` expects `expected` arguments and the payload supplied `supplied`
/// (`PayloadArity`).
pub fn arity_refused(agent: &str, expected: usize, supplied: usize) -> JobOutcome {
    JobOutcome::Failure {
        failure_kind: "PayloadArity".to_string(),
        failure_fingerprint: format!("agent `{agent}` expects {expected} arguments; payload supplied {supplied}"),
        base_delay_ms: REFUSED_DELAY_MS,
    }
}

/// The argument for `agent`'s parameter `param` is not a value of its type
/// (`PayloadType`); `problem` is the public JSON decoder's message.
pub fn argument_refused(agent: &str, param: &str, problem: &str) -> JobOutcome {
    JobOutcome::Failure {
        failure_kind: "PayloadType".to_string(),
        failure_fingerprint: format!("agent `{agent}` param `{param}`: {problem}"),
        base_delay_ms: REFUSED_DELAY_MS,
    }
}

/// `agent` is an action's body, never run as a plain agent job: its input
/// is public JSON, its `requires` is checked against a caller this path
/// cannot supply, and a payload could otherwise carry a forged `Caller`.
/// Workers run actions through the action path (B10-4b).
pub fn action_body_refused(agent: &str) -> JobOutcome {
    JobOutcome::Failure {
        failure_kind: "ActionNotRunAsAgent".to_string(),
        failure_fingerprint: format!(
            "`{agent}` is an action's body; enqueue the action by its name, and a worker runs it through the action path, which checks its input and its `requires`"
        ),
        base_delay_ms: REFUSED_DELAY_MS,
    }
}

/// The failure kind of a job whose task names no agent and no action of
/// the program running it: one added by hand, or stored before the program
/// renamed or removed the agent.
pub const TASK_NOT_DECLARED: &str = "AgentNotDeclared";

/// Why job `job_id`, whose task is `task`, can never run as the program
/// stands, and what to do about it. Waiting cannot make the agent appear,
/// so the job fails at once and is not tried again: every executor answers
/// such a job `JobOutcome::Skip`, and the worker pool records this.
pub fn task_not_declared(task: &str, job_id: &str) -> String {
    format!(
        "the program declares no agent or action named `{task}`, so job `{job_id}` cannot run and is not tried again; \
         restore `{task}` and requeue the job with `corvid jobs retry --job {job_id}`, \
         or cancel it with `corvid jobs cancel --job {job_id}`"
    )
}

/// A job that returned `output`, its result's public JSON: the output's
/// JSON kind and `sha256:<hex>` of its compact text, with object keys
/// sorted.
pub fn succeeded_with(output: &Value) -> JobOutcome {
    let canonical = output.to_string();
    let fingerprint = format!("sha256:{:x}", Sha256::digest(canonical.as_bytes()));
    JobOutcome::Success { output_kind: Some(json_kind(output).to_string()), output_fingerprint: Some(fingerprint) }
}

fn json_kind(json: &Value) -> &'static str {
    match json {
        Value::Null => "null",
        Value::Bool(_) => "bool",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_schedule_envelope_carries_the_arguments_it_wraps() {
        let envelope = json!({"schedule_id": "s", "scheduled_fire_ms": 1, "payload": [1, "a"]});
        assert_eq!(job_arguments(&envelope).unwrap(), &[json!(1), json!("a")]);
        assert_eq!(job_arguments(&json!([true])).unwrap(), &[json!(true)]);
        assert!(matches!(job_arguments(&json!({"x": 1})), Err(JobOutcome::Failure { failure_kind, .. }) if failure_kind == "PayloadShape"));
    }

    #[test]
    fn a_result_is_fingerprinted_by_its_compact_text() {
        let JobOutcome::Success { output_kind, output_fingerprint } = succeeded_with(&json!("hi")) else { panic!() };
        assert_eq!(output_kind.as_deref(), Some("string"));
        assert_eq!(output_fingerprint.unwrap(), format!("sha256:{:x}", Sha256::digest(b"\"hi\"")));
    }
}
