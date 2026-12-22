//! A compiled program run as a durable job (native durable jobs ND-1): its
//! runtime bound to the job a worker names, and the outcome record the run
//! leaves for that worker.

use crate::runtime::Runtime;
use crate::worker_pool::JobOutcome;

/// The durable job a worker runs this binary as, from `CORVID_JOB_QUEUE`
/// (the queue's database) and `CORVID_JOB_ID` (native durable jobs ND-1):
/// the runtime is bound to it as the interpreter's worker binds its run, so
/// every model and tool call is journaled in the same rows and a run that
/// starts again, on either tier, repeats nothing. Neither set: an ordinary
/// run. One without the other, or a queue that cannot be opened, refuses to
/// start rather than run unjournaled.
pub(super) fn bound_to_durable_job(runtime: Runtime) -> Result<Runtime, String> {
    let queue = std::env::var_os("CORVID_JOB_QUEUE").filter(|value| !value.is_empty());
    let job = std::env::var("CORVID_JOB_ID").ok().filter(|value| !value.is_empty());
    match (queue, job) {
        (None, None) => Ok(runtime),
        (Some(queue), Some(job)) => {
            let opened = crate::queue::DurableQueueRuntime::open(&queue)
                .map_err(|error| format!("corvid: the durable job's queue `{}` cannot be opened: {error}", std::path::Path::new(&queue).display()))?;
            Ok(runtime.with_durable_job(std::sync::Arc::new(opened), job))
        }
        (Some(_), None) => Err("corvid: CORVID_JOB_QUEUE is set without CORVID_JOB_ID; a durable job names both".to_string()),
        (None, Some(_)) => Err("corvid: CORVID_JOB_ID is set without CORVID_JOB_QUEUE; a durable job names both".to_string()),
    }
}

/// Leave `outcome` for the worker: the [`JobOutcome`]'s JSON form, written
/// to the file `CORVID_JOB_OUTCOME` names, or to standard error without one
/// so a person running the binary by hand sees it. A record that cannot be
/// written stops the run with status 1, never leaving the worker to guess.
pub(crate) fn record(outcome: &JobOutcome) {
    let text = match serde_json::to_string(outcome) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("corvid: the job's outcome could not be written as JSON: {error}");
            super::process_end::end_process(1);
        }
    };
    match std::env::var_os("CORVID_JOB_OUTCOME").filter(|path| !path.is_empty()) {
        Some(path) => {
            if let Err(error) = std::fs::write(&path, &text) {
                eprintln!("corvid: the job's outcome could not be recorded at `{}`: {error}", std::path::Path::new(&path).display());
                super::process_end::end_process(1);
            }
        }
        None => eprintln!("{text}"),
    }
}
