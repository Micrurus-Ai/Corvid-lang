//! The job journal (batch requests BR-1): inside a durable job, every model
//! and tool call's result is recorded as a checkpoint, and when the job runs
//! again, from the start, as a resumed job does, each recorded result is
//! served instead of calling again. A resumed job then repeats no paid call
//! and no side effect.
//!
//! A call is named by what it is and how many times the same call came
//! before it in this attempt (`call/<kind>/<fingerprint>/<occurrence>`), so
//! a reordering of other calls does not move it. Two layers never journal
//! one call: a function-calling prompt journals its own turns and functions
//! (`crate::prompt_functions`), and runs the functions inside
//! [`already_journaled`], which this journal skips; a request carrying a tool
//! turn is that prompt's, and is skipped too. Calls whose values are never
//! recorded anywhere (secrets, random tokens) are never journaled, and a
//! replay serves from its trace, not the journal.
//!
//! A prompt and a tool call are looked up from `llm_dispatch`. Every other
//! call to a model (an embedding, speech, an image, a transcript, a
//! reranking, a model file's run) reaches the journal through
//! `paid_calls`, and a streamed connector call from `connector_stream`.
//! A read or a write of the program's tables is looked up from
//! `table_replay`; a write's record is not kept here but in the table's
//! own database, where it commits with the write
//! (`crate::tables::job_record`).

use serde_json::{json, Value};

use super::{DurableJobContext, Runtime};
use crate::errors::RuntimeError;
use crate::queue::JobCheckpointKind;

tokio::task_local! {
    static ALREADY_JOURNALED: ();
}

/// Run `future` with its model and tool calls left out of the job journal,
/// because the caller journals their results itself.
pub async fn already_journaled<F: std::future::Future>(future: F) -> F::Output {
    ALREADY_JOURNALED.scope((), future).await
}

/// [`already_journaled`] for code that runs on this thread and blocks on
/// each call itself, as native code does.
pub fn already_journaled_blocking<T>(run: impl FnOnce() -> T) -> T {
    ALREADY_JOURNALED.sync_scope((), run)
}

/// The names one call goes by in a job's journal and in a held request's
/// record (`crate::held_record`) alike.
#[derive(Debug, PartialEq)]
pub(crate) struct CallLabel {
    /// The name the call is recorded under.
    pub label: String,
    /// For a `with repair N` retry, the name earlier releases gave it, from
    /// its exact text. A record they wrote is still read under it, so
    /// a job they started resumes where the words of its retry are
    /// unchanged. `None` for every other call, whose name never changed.
    pub earlier: Option<String>,
}

/// The name of one call: its kind, a fingerprint of what it is, and its
/// occurrence among identical calls in this run, counted in `counts`. A
/// model call that is a `with repair N` retry is fingerprinted by what it
/// answers (the prompt's text and the refused reply,
/// `RepairRetry::answers`), as replay matches it, not by the words saying
/// why the reply was refused; a job resumed by a release that words a
/// refusal differently is served its retry instead of asking again.
pub(crate) fn call_label(counts: &std::sync::Mutex<std::collections::HashMap<String, u64>>, kind: &str, identity: &Value) -> CallLabel {
    match retry_identity(kind, identity) {
        Some(answers) => CallLabel { label: one_label(counts, kind, &answers), earlier: Some(one_label(counts, kind, identity)) },
        None => CallLabel { label: one_label(counts, kind, identity), earlier: None },
    }
}

/// A model call's identity with its text, when that is a retry, put as
/// what the retry answers. The text becomes an object, so it never names
/// the same call as a prompt whose text is a string. A function-calling
/// prompt's retry is a turn of its conversation whose text is the prompt's
/// own: its arguments' feedback turn is put as what it answers instead
/// (`prompt_repair::args_by_what_they_answer`).
fn retry_identity(kind: &str, identity: &Value) -> Option<Value> {
    if kind != "model" {
        return None;
    }
    let rendered = identity.get("rendered").and_then(Value::as_str).and_then(crate::prompt_repair::RepairRetry::answers);
    let args = identity.get("args").and_then(Value::as_array).and_then(|args| crate::prompt_repair::args_by_what_they_answer(args));
    if rendered.is_none() && args.is_none() {
        return None;
    }
    let mut by_what_it_answers = identity.clone();
    if let Some(answers) = rendered {
        by_what_it_answers["rendered"] = json!({ "repair_retry": answers });
    }
    if let Some(args) = args {
        by_what_it_answers["args"] = Value::Array(args);
    }
    Some(by_what_it_answers)
}

impl DurableJobContext {
    /// What this job's call journal holds for a model call, under the name
    /// it gives the call or the one earlier releases gave it. A
    /// function-calling prompt reads with this the retry an earlier release
    /// sent as an ordinary model call, outside its conversation.
    pub(crate) fn recorded_model_call(&self, identity: &Value) -> Result<Option<Value>, RuntimeError> {
        let CallLabel { label, earlier } = self.call_label("model", identity);
        match self.recorded(&label)? {
            Some(result) => Ok(Some(result)),
            None => earlier.map(|earlier| self.recorded(&earlier)).transpose().map(Option::flatten),
        }
    }
}

fn one_label(counts: &std::sync::Mutex<std::collections::HashMap<String, u64>>, kind: &str, identity: &Value) -> String {
    let fingerprint = corvid_models::sha256_hex(json!({ "kind": kind, "identity": identity }).to_string().as_bytes());
    let mut counts = counts.lock().unwrap();
    let occurrence = counts.entry(format!("call:{fingerprint}")).or_default();
    *occurrence += 1;
    format!("call/{kind}/{fingerprint}/{occurrence}")
}

impl DurableJobContext {
    /// The journal's name for this call.
    fn call_label(&self, kind: &str, identity: &Value) -> CallLabel {
        call_label(&self.conversation_counts, kind, identity)
    }

    /// One call's place in this job's journal: served what an earlier
    /// attempt recorded under the call's name, or the one earlier releases
    /// gave it, or to be recorded. Off inside [`already_journaled`].
    pub(super) fn lookup(&self, kind: &str, identity: &Value) -> Result<Journaled, RuntimeError> {
        if ALREADY_JOURNALED.try_with(|_| ()).is_ok() {
            return Ok(Journaled::Off);
        }
        let CallLabel { label, earlier } = self.call_label(kind, identity);
        let recorded = match self.recorded(&label)? {
            Some(result) => Some(result),
            None => match earlier {
                Some(earlier) => self.recorded(&earlier)?,
                None => None,
            },
        };
        Ok(match recorded {
            Some(result) => Journaled::Served(result),
            None => Journaled::Record(label),
        })
    }

    pub(super) fn recorded(&self, label: &str) -> Result<Option<Value>, RuntimeError> {
        let mut journal = self.journal.lock().unwrap();
        if journal.is_none() {
            let state = self.queue.resume_state(&self.job_id)?;
            *journal = Some(
                state
                    .checkpoints
                    .into_iter()
                    .filter(|checkpoint| checkpoint.kind == JobCheckpointKind::CallResult)
                    .filter_map(|checkpoint| checkpoint.payload.get("result").cloned().map(|result| (checkpoint.label, result)))
                    .collect(),
            );
        }
        Ok(journal.as_ref().and_then(|recorded| recorded.get(label).cloned()))
    }

    pub(super) fn record(&self, label: &str, result: &Value) -> Result<(), RuntimeError> {
        self.queue.record_checkpoint(&self.job_id, JobCheckpointKind::CallResult, label, json!({ "result": result }), None)?;
        if let Some(recorded) = self.journal.lock().unwrap().as_mut() {
            recorded.insert(label.to_string(), result.clone());
        }
        Ok(())
    }
}

/// One call's place in the journal: where to record it, or what was
/// recorded.
pub(super) enum Journaled {
    /// Not in a durable job, replaying, or journaled by the caller.
    Off,
    /// Recorded by an earlier attempt: serve it.
    Served(Value),
    /// Not recorded yet: call, then record under this label.
    Record(String),
}

impl Runtime {
    /// Whether this call is journaled, and if so what an earlier attempt
    /// recorded for it.
    ///
    /// Outside a durable job, a run of a request held for approval looks
    /// its calls up in the request's record (`crate::held_record`), which
    /// may refuse a call the record does not hold. A held request has no
    /// prompt that journals its own turns, so there every call is looked
    /// up, a function-calling prompt's turns and functions included.
    pub(super) fn journal_lookup(&self, kind: &str, identity: Value) -> Result<Journaled, RuntimeError> {
        if self.replay_source()?.is_some() {
            return Ok(Journaled::Off);
        }
        let place = if let Some(job) = self.durable_job() {
            job.lookup(kind, &identity)?
        } else {
            match self.held_record() {
                Some(record) => self.held_lookup(record, kind, &identity, &call_named(kind, &identity))?,
                None => Journaled::Off,
            }
        };
        if matches!(place, Journaled::Record(_)) {
            self.refuse_a_call_recorded_under_a_shared_name(kind, &identity)?;
        }
        Ok(place)
    }

    /// Refuses to make a Python call whose record has the usual name two
    /// imports shared in an earlier release. The record holds an answer and
    /// does not say which import gave it, so it cannot be served; and the
    /// call may have paid or sent something, so it is not made again.
    fn refuse_a_call_recorded_under_a_shared_name(&self, kind: &str, identity: &Value) -> Result<(), RuntimeError> {
        let Some(name) = identity.get("tool").and_then(Value::as_str) else { return Ok(()) };
        let Some(usual) = crate::python_calls::usual_name(name) else { return Ok(()) };
        let mut shared = identity.clone();
        shared["tool"] = Value::String(usual.to_string());
        // The first such call: a count of its own, so no call's place moves.
        let counts = std::sync::Mutex::default();
        let (recorded, holder) = if let Some(job) = self.durable_job() {
            (job.recorded(&call_label(&counts, kind, &shared).label)?, "job")
        } else if let Some(record) = self.held_record() {
            (record.recorded_result(&call_label(&counts, kind, &crate::held_record::fingerprint_form(&shared)).label)?, "request")
        } else {
            (None, "")
        };
        if recorded.is_none() {
            return Ok(());
        }
        Err(RuntimeError::Other(format!(
            "this {holder} already called `{usual}`, when two imports of this program had that one name, and its record does not say which of them ran. `{name}` is not called, because that could do its work twice. Look at what the call did, then start a new {holder} for what is left"
        )))
    }

    /// Look a call up in the held request's record, and say in the trace
    /// that a call was served from it, not made.
    pub(super) fn held_lookup(&self, record: &crate::held_record::HeldRecord, kind: &str, identity: &Value, call: &str) -> Result<Journaled, RuntimeError> {
        Ok(match record.look_up(kind, identity, call)? {
            crate::held_record::Looked::Served(result) => {
                self.emit_host_event(crate::held_record::SERVED_EVENT, json!({ "call": call }));
                Journaled::Served(result)
            }
            crate::held_record::Looked::Record(label) => Journaled::Record(label),
        })
    }

    /// Whether a function-calling prompt's own turns are looked up here:
    /// in a held request's run, where no prompt journals its own turns.
    pub(super) fn journals_prompt_turns(&self) -> bool {
        self.durable_job().is_none() && self.held_record().is_some()
    }

    /// Record a call's result under the label [`Runtime::journal_lookup`]
    /// gave.
    pub(crate) fn journal_record(&self, label: &str, result: &Value) -> Result<(), RuntimeError> {
        if let Some(job) = self.durable_job() {
            return job.record(label, result);
        }
        match self.held_record() {
            Some(record) => record.record(label, result),
            None => Ok(()),
        }
    }
}

/// A looked-up call as a person reads it: the tool, prompt or table
/// operation it is.
fn call_named(kind: &str, identity: &Value) -> String {
    let name = identity.get("tool").or_else(|| identity.get("prompt")).and_then(Value::as_str);
    match (kind, name) {
        ("model", Some(prompt)) => format!("the prompt `{prompt}`"),
        (_, Some(name)) => format!("`{}`", name.strip_prefix("table:").unwrap_or(name)),
        _ => format!("a {kind} call"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::held_record::{CallRecordStore, HeldRecord};
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    const SHARED: &str = "python:./pay.charge";
    const APART: &str = "python:./pay.charge as pay in lib/second.cor";

    /// A runtime that makes no Python call: one that gets as far as the call
    /// fails with other words.
    fn runtime() -> Runtime {
        Runtime::builder().build()
    }

    /// A job an earlier release left partway journaled both calls under the
    /// one name. Resumed, it stops, and does not make the call again; a call
    /// it never made goes on.
    #[tokio::test]
    async fn a_job_does_not_repeat_a_call_two_imports_shared_the_name_of() {
        let queue = Arc::new(crate::queue::DurableQueueRuntime::open_in_memory().unwrap());
        let job = queue.enqueue("pay", json!({}), 1, 0.0, None, None).unwrap();
        let label = named_as_before("tool", &json!({ "tool": SHARED, "args": [5] }), 1);
        queue.record_checkpoint(&job.id, JobCheckpointKind::CallResult, &label, json!({ "result": "paid" }), None).unwrap();

        let resumed = runtime().with_durable_job(queue.clone(), job.id.clone());
        let refused = resumed.call_tool(APART, vec![json!(5)]).await.unwrap_err().to_string();
        for says in ["this job already called `python:./pay.charge`", "does not say which", "is not called", "start a new job"] {
            assert!(refused.contains(says), "{refused}");
        }
        let other = resumed.call_tool(APART, vec![json!(6)]).await.unwrap_err().to_string();
        assert!(!other.contains("already called"), "a call never made is not refused so: {other}");
    }

    #[derive(Default)]
    struct Kept(Mutex<HashMap<String, Value>>, AtomicUsize);

    impl CallRecordStore for Kept {
        fn recorded(&self, _key: &str) -> Result<HashMap<String, Value>, String> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn record(&self, _key: &str, _label: &str, _result: &Value) -> Result<(), String> {
            self.1.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    /// The same for the record of a request held for approval.
    #[tokio::test]
    async fn a_held_request_does_not_repeat_a_call_two_imports_shared_the_name_of() {
        let store = Arc::new(Kept::default());
        store.0.lock().unwrap().insert(named_as_before("tool", &json!({ "tool": SHARED, "args": [5] }), 1), json!("paid"));
        let held = runtime().with_held_record(Arc::new(HeldRecord::first_run(store.clone(), "k")));
        let refused = held.call_tool(APART, vec![json!(5)]).await.unwrap_err().to_string();
        assert!(refused.contains("this request already called `python:./pay.charge`") && refused.contains("is not called"), "{refused}");
        assert_eq!(store.1.load(Ordering::SeqCst), 0, "nothing is recorded");
    }

    /// Run again once a person has approved it, the same request stops
    /// before its last approved step: that call is not the one they saw,
    /// so it is not made, and the reviewer is told which it is.
    #[tokio::test]
    async fn an_approved_request_stops_at_a_call_two_imports_shared_the_name_of() {
        let store = Arc::new(Kept::default());
        store.0.lock().unwrap().insert(named_as_before("tool", &json!({ "tool": SHARED, "args": [5] }), 1), json!("paid"));
        let granted = Arc::new(crate::granted_approval::GrantedApprover::steps(vec![("Pay".to_string(), vec![])], "next".into()));
        let approved = runtime().with_held_record(Arc::new(HeldRecord::approved_run(store.clone(), "k", granted.clone())));
        let refused = approved.call_tool(APART, vec![json!(5)]).await.unwrap_err();
        assert!(matches!(&refused, RuntimeError::WorkBeforeApprovalChanged { call } if call.contains(APART)), "{refused}");
        assert!(granted.work_changed().is_some_and(|call| call.contains(APART)), "the reviewer is told");
        assert_eq!(store.1.load(Ordering::SeqCst), 0, "nothing is recorded");
    }

    fn counts() -> std::sync::Mutex<std::collections::HashMap<String, u64>> {
        std::sync::Mutex::default()
    }

    /// How every release so far named a call, kept here so a change to
    /// how a call is named cannot pass unnoticed: a journal written then
    /// must still be read.
    fn named_as_before(kind: &str, identity: &Value, occurrence: u64) -> String {
        let fingerprint = corvid_models::sha256_hex(json!({ "kind": kind, "identity": identity }).to_string().as_bytes());
        format!("call/{kind}/{fingerprint}/{occurrence}")
    }

    /// A plain model call and a tool call keep the name they always had;
    /// a retry is named by what it answers, so its name is the same
    /// whatever its refusal says, and still carries the name earlier
    /// releases gave it (readiness item 421).
    #[test]
    fn a_retry_is_named_by_what_it_answers_and_every_other_call_as_before() {
        let plain = json!({ "prompt": "guess", "model": "gpt", "rendered": "Who is the oldest?", "args": [] });
        let tool = json!({ "tool": "lookup", "args": ["Ana"] });
        let counted = counts();
        assert_eq!(call_label(&counted, "model", &plain), CallLabel { label: named_as_before("model", &plain, 1), earlier: None });
        assert_eq!(call_label(&counted, "model", &plain), CallLabel { label: named_as_before("model", &plain, 2), earlier: None });
        assert_eq!(call_label(&counted, "tool", &tool), CallLabel { label: named_as_before("tool", &tool, 1), earlier: None });

        let reply = json!({ "age": 969 });
        let retry = |prompt: &str, reply: &Value, refusal: &str| {
            json!({ "prompt": "guess", "model": "gpt", "rendered": crate::prompt_repair_rendered(prompt, reply, crate::RefusedBy::Type, refusal), "args": [] })
        };
        let before = retry("Who is the oldest?", &reply, "at `age`: expected a number between 0 and 150, found 969");
        let now = retry("Who is the oldest?", &reply, "`age`: Write a number between 0 and 150 (this value is 969, which `between(0, 150)` refuses)");
        let first = call_label(&counts(), "model", &before);
        let second = call_label(&counts(), "model", &now);
        assert_eq!(first.label, second.label, "the same retry, worded two ways");
        assert_eq!(first.earlier, Some(named_as_before("model", &before, 1)));
        assert_eq!(second.earlier, Some(named_as_before("model", &now, 1)));
        assert_ne!(first.label, named_as_before("model", &before, 1));

        // Another prompt text or another refused reply is another call.
        assert_ne!(call_label(&counts(), "model", &retry("Who is the youngest?", &reply, "x")).label, first.label);
        assert_ne!(call_label(&counts(), "model", &retry("Who is the oldest?", &json!({ "age": 970 }), "x")).label, first.label);
        // A tool whose argument reads as a retry is still named as before.
        let tool_with_text = json!({ "tool": "lookup", "rendered": crate::prompt_repair_rendered("a", &reply, crate::RefusedBy::Type, "b") });
        assert_eq!(call_label(&counts(), "tool", &tool_with_text).earlier, None);
    }
}
