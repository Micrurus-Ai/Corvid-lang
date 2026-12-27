//! Durable action runs (DR-2): an action that can reach a `with batch`
//! prompt runs as a durable job, through the run receipt live fan-out
//! progress designed.
//!
//! - **Admission.** `POST /actions/<name>` with `Prefer: respond-async` takes
//!   every check it takes today, then the run is enqueued in serve's own
//!   durable queue under `CORVID_SERVE_DATA_DIR`, with its input as the
//!   action's public JSON, and bound in this store to its run ID, its job,
//!   its action, and the person and tenant who started it. The receipt is
//!   the same `202` every run receipt is.
//! - **Running.** Serve's worker leases the job, renews the lease while the
//!   run is busy, and runs the action as the person who started it, through
//!   the path every action call takes. Their authority is checked afresh
//!   before every run: if they have lost it, the run ends `failed` with
//!   `access_revoked`, and nothing more is sent on their behalf. A run that
//!   ends waiting on a provider releases its worker (batch requests BR-2)
//!   and runs again at its time, its earlier calls served from its journal.
//! - **Reading.** `GET /runs/<run>` reads the persisted run and its job, so a
//!   page reopened after a restart reads the same run: `queued`, `running`,
//!   `waiting` (with the provider's reason, its counts when it reports them,
//!   and the next check as an absolute time), then `succeeded` or `failed`
//!   with the result and `expires_at_ms`. That deadline is fixed when the
//!   run ends, from the program's `runs kept:`, and no read extends it.
//!
//! The worker keeps at most the program's `runs at once:` runs busy
//! (durable run concurrency DC-1), leasing ready runs in the queue's order
//! whenever one of its slots is free. A run that waits releases its slot,
//! so waiting runs never hold one.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use corvid_runtime::queue::{DurableQueueRuntime, JobCheckpointKind, QueueJob, QueueJobStatus};
use corvid_runtime::run_progress::RunState;
use rusqlite::{params, Connection, OptionalExtension};

use super::actions::ActionEndpoint;
use super::{EnforcedRouteActor, ServeState};

/// How long a lease lasts unless it is renewed. A busy run's lease is kept
/// by the heartbeat every worker uses (`corvid_runtime::held_lease`),
/// which renews it every third of this.
const LEASE_TTL_MS: u64 = 60_000;
/// How long the worker sleeps when no run is ready.
const IDLE: Duration = Duration::from_millis(500);

/// One durable run, as it is stored.
#[derive(Debug, Clone)]
pub(super) struct DurableRun {
    /// Raised each time what a reader sees changes: the stream's event ID,
    /// increasing across restarts because it is stored.
    revision: u64,
    pub(super) run: String,
    pub(super) job: String,
    pub(super) action: String,
    pub(super) actor_id: String,
    pub(super) tenant_id: String,
    activity: Option<String>,
    ended: Option<Ended>,
}

#[derive(Debug, Clone)]
struct Ended {
    state: RunState,
    status: u16,
    body: serde_json::Value,
    expires_at_ms: u64,
}

/// The program's durable runs and the queue that runs them.
pub(super) struct DurableRuns {
    store: Mutex<Connection>,
    pub(super) queue: Arc<DurableQueueRuntime>,
    kept_ms: u64,
    /// `runs at once:`: how many runs may be busy at once.
    at_once: u32,
    worker_id: String,
    /// How many leases this process has taken: each is taken under its own
    /// name, so a run that lost its lease can never pass for the run that
    /// holds it now, even one of this process.
    leases_taken: std::sync::atomic::AtomicU64,
    /// The progress of each run busy in this process, by run, which a
    /// cancel asks to stop (cancel a run CR-1).
    busy: Mutex<std::collections::HashMap<String, Arc<corvid_runtime::run_progress::RunProgress>>>,
}

impl DurableRuns {
    /// Open the run store and queue under `dir`, keeping finished runs for
    /// `kept_ms` and running at most `at_once` of them at a time, and at
    /// most each action's own count of its runs (DC-2). The queue leases
    /// ready runs in order, passing over a run whose action is at its count.
    pub(super) fn open(dir: &Path, kept_ms: u64, at_once: u32, per_action: &[(String, u32)]) -> Result<Self, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create `{}`: {e}", dir.display()))?;
        let queue = DurableQueueRuntime::open(dir.join("durable_jobs.sqlite")).map_err(|e| e.to_string())?;
        for (action, count) in per_action {
            queue.set_task_concurrency_limit(action, u64::from(*count)).map_err(|e| e.to_string())?;
        }
        let store = Connection::open(dir.join("durable_runs.sqlite")).map_err(|e| e.to_string())?;
        store
            .execute_batch(
                "create table if not exists durable_runs (
                    run text primary key,
                    job text not null unique,
                    action text not null,
                    actor_id text not null,
                    tenant_id text not null,
                    activity text,
                    created_ms integer not null,
                    ended_state text,
                    result_status integer,
                    result_body text,
                    expires_at_ms integer,
                    revision integer not null default 1,
                    progress_groups text
                )",
            )
            .map_err(|e| e.to_string())?;
        // A store made before live progress for durable runs (FP-4).
        let has_groups: bool = store
            .query_row("select count(*) from pragma_table_info('durable_runs') where name = 'progress_groups'", [], |row| row.get::<_, i64>(0))
            .map(|n| n > 0)
            .map_err(|e| e.to_string())?;
        if !has_groups {
            store.execute("alter table durable_runs add column progress_groups text", []).map_err(|e| e.to_string())?;
        }
        Ok(Self {
            store: Mutex::new(store),
            queue: Arc::new(queue),
            kept_ms,
            at_once: at_once.max(1),
            worker_id: format!("serve-{}", crate::serve_auth::pkce::random_token()),
            leases_taken: std::sync::atomic::AtomicU64::new(0),
            busy: Mutex::new(std::collections::HashMap::new()),
        })
    }

    /// The name the next lease is taken under: this process's, and the
    /// lease's number in it.
    fn next_lease_owner(&self) -> String {
        format!("{}-{}", self.worker_id, self.leases_taken.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }

    fn admit(&self, run: &DurableRun) -> Result<(), String> {
        self.store
            .lock()
            .unwrap()
            .execute(
                "insert into durable_runs (run, job, action, actor_id, tenant_id, activity, created_ms) values (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![run.run, run.job, run.action, run.actor_id, run.tenant_id, run.activity, super::epoch_ms() as i64],
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn find(&self, column: &str, value: &str) -> Option<DurableRun> {
        let store = self.store.lock().unwrap();
        let sql = format!(
            "select run, job, action, actor_id, tenant_id, activity, ended_state, result_status, result_body, expires_at_ms, revision from durable_runs where {column} = ?1"
        );
        let found = store
            .query_row(&sql, params![value], |row| {
                let ended = match row.get::<_, Option<String>>(6)? {
                    Some(state) => Some(Ended {
                        // Read as written: a record from before `returned`
                        // existed says `failed` for a returned error, and
                        // stays `failed`. A word no release wrote is read
                        // `failed`, as it always was.
                        state: RunState::ended_from_word(&state).unwrap_or(RunState::Failed),
                        status: row.get::<_, i64>(7)? as u16,
                        body: serde_json::from_str(&row.get::<_, String>(8)?).unwrap_or_default(),
                        expires_at_ms: row.get::<_, i64>(9)? as u64,
                    }),
                    None => None,
                };
                Ok(DurableRun {
                    revision: row.get::<_, i64>(10)? as u64,
                    run: row.get(0)?,
                    job: row.get(1)?,
                    action: row.get(2)?,
                    actor_id: row.get(3)?,
                    tenant_id: row.get(4)?,
                    activity: row.get(5)?,
                    ended,
                })
            })
            .optional()
            .ok()
            .flatten()?;
        // A run past its retention is gone: forgotten here, and unavailable
        // to every reader alike.
        if found.ended.as_ref().is_some_and(|ended| super::epoch_ms() >= ended.expires_at_ms) {
            let _ = store.execute("delete from durable_runs where run = ?1", params![found.run]);
            return None;
        }
        Some(found)
    }

    /// The activity record of each run that has not ended: the queue holds
    /// these, across restarts.
    pub(super) fn unended_activities(&self) -> Vec<String> {
        let store = self.store.lock().unwrap();
        let Ok(mut select) = store.prepare("select activity from durable_runs where ended_state is null and activity is not null") else {
            return Vec::new();
        };
        let found = select.query_map([], |row| row.get::<_, String>(0)).map(|rows| rows.flatten().collect());
        found.unwrap_or_default()
    }

    pub(super) fn by_run(&self, run: &str) -> Option<DurableRun> {
        self.find("run", run)
    }

    fn by_job(&self, job: &str) -> Option<DurableRun> {
        self.find("job", job)
    }

    /// Record how the run ended; its expiry is fixed now, once.
    fn end(&self, run: &str, state: RunState, status: u16, body: &serde_json::Value) {
        let expires = super::epoch_ms().saturating_add(self.kept_ms);
        let _ = self.store.lock().unwrap().execute(
            "update durable_runs set ended_state = ?2, result_status = ?3, result_body = ?4, expires_at_ms = ?5, revision = revision + 1 where run = ?1 and ended_state is null",
            params![run, state.word(), status as i64, body.to_string(), expires as i64],
        );
    }

    /// The fan-out groups recorded for the run, as a reader last saw them.
    fn groups(&self, run: &str) -> Vec<corvid_runtime::run_progress::GroupProgress> {
        let stored: Option<String> = self
            .store
            .lock()
            .unwrap()
            .query_row("select progress_groups from durable_runs where run = ?1", params![run], |row| row.get(0))
            .optional()
            .ok()
            .flatten()
            .flatten();
        stored.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Record the groups of a run still going (`ended` false), as
    /// [`run_progress::in_flight`] reads them, brought forward from what is
    /// stored and never back; or, once it ended, its final groups exactly.
    /// Readers wake when that changed them.
    fn record_groups(&self, run: &str, live: &[corvid_runtime::run_progress::GroupProgress], ended: bool) {
        use corvid_runtime::run_progress;
        let stored = self.groups(run);
        let recorded = if ended { live.to_vec() } else { run_progress::merge_forward(&stored, &run_progress::in_flight(live)) };
        if recorded == stored {
            return;
        }
        let text = serde_json::to_string(&recorded).unwrap_or_else(|_| "[]".into());
        let _ = self.store.lock().unwrap().execute(
            "update durable_runs set progress_groups = ?2, revision = revision + 1 where run = ?1",
            params![run, text],
        );
    }

    /// What a reader sees of the run changed: it started running, or it
    /// waits again.
    fn changed(&self, run: &str) {
        let _ = self.store.lock().unwrap().execute("update durable_runs set revision = revision + 1 where run = ?1", params![run]);
    }
}

/// Admit a durable run of `endpoint` for `enforced`, already authorized with
/// its inputs decoded, and answer `202` with its receipt.
pub(super) fn start(
    state: &Arc<ServeState>,
    runs: &DurableRuns,
    endpoint: &ActionEndpoint,
    enforced: &EnforcedRouteActor,
    inputs: Vec<corvid_vm::Value>,
    trace: &serde_json::Value,
) -> Response {
    let types_by_id: std::collections::HashMap<_, _> = state.ir.types.iter().map(|t| (t.id, t)).collect();
    let payload = match crate::action_calls::encode_json_input(endpoint, &inputs, &types_by_id) {
        Ok(payload) => payload,
        Err(problem) => return refusal(StatusCode::BAD_REQUEST, "invalid_input", problem),
    };
    // The run's activity record is made once, at admission; each run of
    // the job continues it.
    let activity = match trace["activity"].as_str() {
        Some(id) => Some(id.to_string()),
        None => super::activity_log::begin(state, endpoint, enforced, &inputs, trace),
    };
    // The record is the queue's from here: a worker runs the job again
    // after a restart, so a server's end does not end the record.
    super::activity_log::handed_to_queue(state, activity.as_deref());
    // The agent's declared `@retry(max_attempts: N)`: N attempts, so N - 1
    // retries; none declared, none made.
    let retries = retry_policy(state, endpoint).map_or(0, |(attempts, _)| attempts.saturating_sub(1));
    let job = match runs.queue.enqueue(endpoint.name.clone(), payload, retries, 0.0, None, None) {
        Ok(job) => job,
        Err(error) => return refusal(StatusCode::SERVICE_UNAVAILABLE, "durable_queue_unavailable", error.to_string()),
    };
    let run = DurableRun {
        revision: 1,
        run: format!("r{}", crate::serve_auth::pkce::random_token()),
        job: job.id,
        action: endpoint.name.clone(),
        actor_id: enforced.actor.id.clone(),
        tenant_id: enforced.actor.tenant_id.clone(),
        activity,
        ended: None,
    };
    if let Err(problem) = runs.admit(&run) {
        return refusal(StatusCode::SERVICE_UNAVAILABLE, "durable_queue_unavailable", problem);
    }
    super::action_runs::receipt(&run.run)
}

/// `GET /runs/<run>` for a durable run the caller may read.
pub(super) fn status(runs: &DurableRuns, run: &DurableRun) -> Response {
    let mut response = Json(read(runs, run, true)).into_response();
    super::action_runs::private(response.headers_mut());
    response
}

/// What a reader sees of the run: its state, what it waits on, and, for the
/// status read (`with_result`), its result and expiry once it ended.
fn read(runs: &DurableRuns, run: &DurableRun, with_result: bool) -> serde_json::Value {
    let mut body = serde_json::json!({ "run": run.run, "action": run.action, "groups": runs.groups(&run.run) });
    match &run.ended {
        Some(ended) => {
            body["state"] = ended.state.word().into();
            if with_result {
                body["result"] = serde_json::json!({ "status": ended.status, "body": ended.body });
                body["expires_at_ms"] = ended.expires_at_ms.into();
            }
        }
        None => {
            match runs.queue.get(&run.job).ok().flatten() {
                Some(job) if job.status == QueueJobStatus::Leased => body["state"] = "running".into(),
                Some(job) if job.status == QueueJobStatus::ProviderWait => {
                    body["state"] = "waiting".into();
                    body["waiting"] = waiting(runs, &job);
                }
                _ => body["state"] = "queued".into(),
            }
        }
    }
    body
}

/// `GET /runs/<run>/progress` for a durable run: its snapshots as
/// Server-Sent Events, the current one first, one each time its stored
/// revision rises, the final one carrying `succeeded` or `failed`, then the
/// stream closes. The revision is the event ID, so IDs keep increasing
/// across restarts and a page that reconnects accepts the next snapshot.
/// Access is checked again before every event and every second while idle.
pub(super) fn progress(state: Arc<ServeState>, run: String, headers: HeaderMap) -> Response {
    struct Feed {
        state: Arc<ServeState>,
        run: String,
        headers: HeaderMap,
        sent: Option<u64>,
        done: bool,
    }
    let feed = Feed { state, run, headers, sent: None, done: false };
    let events = futures::stream::unfold(feed, |mut feed| async move {
        loop {
            if feed.done {
                return None;
            }
            let (runs, run) = match readable(&feed.state, &feed.run, &feed.headers) {
                Some(Ok(found)) => found,
                _ => return None,
            };
            if feed.sent.map_or(true, |sent| run.revision > sent) {
                feed.sent = Some(run.revision);
                feed.done = run.ended.is_some();
                let snapshot = read(&runs, &run, false);
                let event = axum::response::sse::Event::default().id(run.revision.to_string()).event("progress").json_data(&snapshot);
                return event.ok().map(|event| (event, feed));
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    let mut response = axum::response::Sse::new(futures::StreamExt::map(events, Ok::<_, std::convert::Infallible>)).into_response();
    super::action_runs::private(response.headers_mut());
    response
}

/// What a waiting run waits on: the provider's reason, its counts when it
/// reports them (`null` when it does not; zero is a count), and when the
/// worker checks next, as an absolute time.
fn waiting(runs: &DurableRuns, job: &QueueJob) -> serde_json::Value {
    let latest_batch_step = runs
        .queue
        .resume_state(&job.id)
        .ok()
        .and_then(|state| {
            state
                .checkpoints
                .into_iter()
                .filter(|checkpoint| checkpoint.kind == JobCheckpointKind::CallResult && checkpoint.label.ends_with("/batch"))
                .last()
        })
        .map(|checkpoint| checkpoint.payload["result"].clone())
        .unwrap_or_default();
    serde_json::json!({
        "reason": job.failure_fingerprint,
        "finished": latest_batch_step["finished"],
        "total": latest_batch_step["total"],
        "next_check_ms": job.next_run_ms,
    })
}

/// Serve's worker for its durable runs: whenever fewer than `runs at once:`
/// runs are busy, lease the next ready run and run it beside the others.
pub(super) fn spawn_worker(state: Arc<ServeState>) {
    tokio::spawn(async move {
        let Some(runs) = state.durable_runs.clone() else { return };
        let slots = Arc::new(tokio::sync::Semaphore::new(runs.at_once as usize));
        loop {
            let Ok(slot) = slots.clone().acquire_owned().await else { return };
            match runs.queue.lease_next(runs.next_lease_owner(), LEASE_TTL_MS) {
                Ok(Some(job)) => {
                    let (state, runs) = (state.clone(), runs.clone());
                    tokio::spawn(async move {
                        run_one(&state, &runs, job).await;
                        drop(slot);
                    });
                }
                Ok(None) => {
                    drop(slot);
                    tokio::time::sleep(IDLE).await;
                }
                Err(error) => {
                    drop(slot);
                    eprintln!("durable runs: cannot lease a run: {error}");
                    tokio::time::sleep(IDLE * 10).await;
                }
            }
        }
    });
}

/// How long the recorder gathers changes before it writes them, so a group
/// of many branches costs a few writes a second, not one per branch.
const PROGRESS_RECORD_EVERY: Duration = Duration::from_millis(250);

/// Record each change of a running run's fan-out until the run stops it.
fn record_progress(
    runs: Arc<DurableRuns>,
    run: String,
    mut changes: tokio::sync::watch::Receiver<corvid_runtime::run_progress::ProgressSnapshot>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while changes.changed().await.is_ok() {
            tokio::time::sleep(PROGRESS_RECORD_EVERY).await;
            let groups = changes.borrow_and_update().groups.clone();
            let (runs, run) = (runs.clone(), run.clone());
            let _ = tokio::task::spawn_blocking(move || runs.record_groups(&run, &groups, false)).await;
        }
    })
}

async fn run_one(state: &Arc<ServeState>, runs: &Arc<DurableRuns>, job: QueueJob) {
    // The name this lease was taken under.
    let worker = job.lease_owner.clone().unwrap_or_default();
    let release =|problem: String| {
        let _ = runs.queue.complete_leased(&job.id, &worker, Some("durable_run_refused".into()), Some(problem));
    };
    let Some(run) = runs.by_job(&job.id) else {
        return release("no durable run is bound to this job".into());
    };
    // The run is busy from now, unless a cancel ended it first (cancel a
    // run CR-1). Registering and checking under the lock a cancel takes
    // means a cancel either finds the run busy and asks it to stop, or ends
    // it before this worker runs anything.
    let progress = corvid_runtime::run_progress::RunProgress::new(run.run.clone());
    {
        let mut busy = runs.busy.lock().unwrap();
        if runs.by_run(&run.run).map_or(true, |current| current.ended.is_some()) {
            drop(busy);
            return release("the run already ended".into());
        }
        busy.insert(run.run.clone(), progress.clone());
    }
    // Every way out of the worker below forgets the run as busy, unless
    // the run is busy again under a later lease: that entry is not this
    // worker's to forget.
    struct Forget<'a>(&'a DurableRuns, String, Arc<corvid_runtime::run_progress::RunProgress>);
    impl Drop for Forget<'_> {
        fn drop(&mut self) {
            let mut busy = self.0.busy.lock().unwrap();
            if busy.get(&self.1).is_some_and(|current| Arc::ptr_eq(current, &self.2)) {
                busy.remove(&self.1);
            }
        }
    }
    let _busy = Forget(runs, run.run.clone(), progress.clone());
    let Some(endpoint) = state.action_catalog.iter().find(|action| action.name == run.action).cloned() else {
        runs.end(&run.run, RunState::Failed, 500, &serde_json::json!({ "error": "unknown_action", "detail": format!("no action `{}`", run.action) }));
        return release(format!("no action `{}`", run.action));
    };
    // The person's authority, read afresh before every run.
    let enforced = match super::authorize_stored_actor(state, &run.actor_id, &run.tenant_id, &endpoint.policy, &endpoint.path) {
        Ok(enforced) => enforced,
        Err(_) => {
            runs.end(
                &run.run,
                RunState::Failed,
                403,
                &serde_json::json!({ "error": "access_revoked", "detail": "the person who started this run can no longer call this action, so it stopped" }),
            );
            return release("access_revoked".into());
        }
    };
    let types_by_id: std::collections::HashMap<_, _> = state.ir.types.iter().map(|t| (t.id, t)).collect();
    let inputs = match crate::action_calls::decode_json_input(&endpoint, &job.payload, &types_by_id, crate::action_calls::Rules { ir: &state.ir, runtime: Some(&state.runtime) }) {
        Ok(inputs) => inputs,
        Err(refused) => {
            runs.end(&run.run, RunState::Failed, 400, &refused);
            return release("the stored input no longer reads as the action's input".into());
        }
    };
    runs.changed(&run.run);
    // Keep the lease while the run is busy, so no other worker takes it.
    let held = corvid_runtime::held_lease::HeldLease::keep(runs.queue.clone(), job.id.clone(), worker.clone(), LEASE_TTL_MS);
    let lease = held.signal();
    let trace = serde_json::json!({ "surface": "durable_run", "run": run.run, "activity": run.activity });
    // The run's fan-out, recorded as it happens (live fan-out progress
    // FP-4), so a page that reopens, or reads after a restart, sees it.
    let recorder = record_progress(runs.clone(), run.run.clone(), progress.subscribe());
    let admitted = tokio::select! {
        admitted = super::actions::run_admitted_in_job(state, &endpoint, &enforced, inputs, trace, runs.queue.clone(), job.id.clone(), progress.clone()) => Some(admitted),
        _ = lease.lost() => None,
    };
    recorder.abort();
    // The lease was lost (this process was stopped for longer than the
    // lease, and the run was leased again): the run is not this worker's
    // any more. It stopped above, and nothing is recorded for it here;
    // whoever holds the lease now records how it goes. The queue keeps why
    // in the job's `lease_lost` audit event.
    let (false, Some(admitted)) = (held.release(), admitted) else {
        eprintln!("durable runs: run `{}` is no longer this worker's (its lease was lost), so it stopped here", run.run);
        return;
    };
    // A run asked to stop ends cancelled, unless it finished first (cancel
    // a run CR-1): it neither waits again nor retries. Its record and log
    // were written where it stopped (`actions::run_with`).
    let finished_first = matches!(&admitted, super::actions::JobRun::Ended { ended: RunState::Succeeded, .. });
    if progress.cancel_requested() && !finished_first {
        runs.record_groups(&run.run, &progress.snapshot().groups, true);
        runs.end(&run.run, RunState::Cancelled, super::action_runs::CANCELLED_STATUS, &super::action_runs::cancelled_result());
        let _ = runs.queue.complete_leased(&job.id, &worker, Some(RunState::Cancelled.word().into()), None);
        return;
    }
    // A run that waits or retries keeps its groups open; one that ended
    // shows how its branches ended.
    let ended = matches!(&admitted, super::actions::JobRun::Ended { failed_to_run, .. } if !*failed_to_run || job.attempts >= job.max_retries);
    runs.record_groups(&run.run, &progress.snapshot().groups, ended);
    match admitted {
        super::actions::JobRun::Waiting { until_ms, reason } => {
            if let Err(error) = runs.queue.wait_leased(&job.id, &worker, until_ms, reason) {
                eprintln!("durable runs: cannot release a waiting run: {error}");
            }
            runs.changed(&run.run);
        }
        super::actions::JobRun::Ended { failed_to_run: true, .. } if job.attempts < job.max_retries => {
            // It did not finish, and the agent's `@retry` allows another
            // attempt: the job waits its backoff, and its journal spares
            // every call the failed attempt made.
            let backoff = retry_policy(state, &endpoint).and_then(|(_, backoff)| backoff);
            let delay = |attempts: u64| match backoff {
                Some((true, base)) => base.saturating_mul(1u64.checked_shl(attempts.saturating_sub(1).min(32) as u32).unwrap_or(u64::MAX)),
                Some((false, base)) => base.saturating_mul(attempts),
                None => 0,
            };
            if let Err(error) = runs.queue.fail_leased_with(&job.id, &worker, "durable_run_failed", "the run did not finish; retrying as its @retry says", &delay) {
                eprintln!("durable runs: cannot schedule a retry: {error}");
            }
            runs.changed(&run.run);
        }
        super::actions::JobRun::Ended { response, ended, .. } => {
            let (status, body) = super::action_runs::reply_result(response).await;
            // Stored in the run's own words: `succeeded`, `returned` for a
            // declared error it answered, `failed` for one that did not
            // answer, as a run that is not durable ends.
            runs.end(&run.run, ended, status, &body);
            let _ = runs.queue.complete_leased(&job.id, &worker, Some(ended.word().into()), None);
        }
    }
}

/// The run a caller asks for, when they may read it: the action's policy
/// holds for them now, and they are the person in the tenant who started
/// it. Anyone else is told there is no such run.
pub(super) fn readable(state: &Arc<ServeState>, id: &str, headers: &HeaderMap) -> Option<Result<(Arc<DurableRuns>, DurableRun), Response>> {
    reachable(state, id, headers, super::HttpMethod::Get)
}

/// [`readable`] for a request of `method`, a session's POST carrying its
/// CSRF token.
pub(super) fn reachable(
    state: &Arc<ServeState>,
    id: &str,
    headers: &HeaderMap,
    method: super::HttpMethod,
) -> Option<Result<(Arc<DurableRuns>, DurableRun), Response>> {
    let runs = state.durable_runs.clone()?;
    let run = runs.by_run(id)?;
    let endpoint = state.action_catalog.iter().find(|action| action.name == run.action)?.clone();
    Some(super::action_runs::caller_is_starter(state, &endpoint, &run.actor_id, &run.tenant_id, headers, method).map(|()| (runs, run)))
}

/// Cancel a durable run (cancel a run CR-1). One busy in this process is
/// asked to stop at its next call and answers `202`; one queued or waiting
/// is cancelled in the queue, so no worker takes it again, and ends now; one
/// that ended is left as it is. The latter two answer `200`. Either way its
/// call's record says `cancelled` once it stops.
pub(super) fn cancel(state: &ServeState, runs: &DurableRuns, run: &DurableRun) -> Response {
    let mut status = StatusCode::OK;
    if run.ended.is_none() {
        // Under the lock a worker takes to start the run (see `run_one`).
        let busy = runs.busy.lock().unwrap();
        match busy.get(&run.run) {
            Some(progress) => {
                progress.request_cancel();
                status = StatusCode::ACCEPTED;
            }
            None => {
                let _ = runs.queue.cancel(&run.job);
                runs.end(&run.run, RunState::Cancelled, super::action_runs::CANCELLED_STATUS, &super::action_runs::cancelled_result());
                super::activity_log::stopped_by_person(state, run.activity.as_deref());
            }
        }
    }
    let current = runs.by_run(&run.run).unwrap_or_else(|| run.clone());
    let mut response = (status, Json(read(runs, &current, true))).into_response();
    super::action_runs::private(response.headers_mut());
    response
}

fn refusal(status: StatusCode, error: &str, detail: String) -> Response {
    let mut response = (status, Json(serde_json::json!({ "error": error, "detail": detail }))).into_response();
    super::action_runs::private(response.headers_mut());
    response
}

/// The agent's declared `@retry`: its attempts, and its backoff as
/// (exponential, base milliseconds).
fn retry_policy(state: &Arc<ServeState>, endpoint: &ActionEndpoint) -> Option<(u64, Option<(bool, u64)>)> {
    let agent = state.ir.agents.iter().find(|agent| agent.name == endpoint.agent)?;
    agent.retry_max_attempts.map(|attempts| (attempts, agent.retry_backoff_ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored(runs: &DurableRuns, run: &str) -> DurableRun {
        let admitted = DurableRun {
            revision: 1,
            run: run.into(),
            job: format!("job-{run}"),
            action: "look".into(),
            actor_id: "ana".into(),
            tenant_id: "public".into(),
            activity: None,
            ended: None,
        };
        runs.admit(&admitted).unwrap();
        admitted
    }

    /// A durable run ends in its own state's word, `returned` among them,
    /// and reads back as it was stored. A record written before `returned`
    /// existed says `failed` for a returned error, and reads back `failed`,
    /// never reinterpreted.
    #[test]
    fn a_durable_runs_end_reads_back_as_it_was_stored() {
        let dir = tempfile::tempdir().unwrap();
        let runs = DurableRuns::open(dir.path(), 60_000, 1, &[]).unwrap();
        for (run, state) in [("r1", RunState::Succeeded), ("r2", RunState::Returned), ("r3", RunState::Failed), ("r4", RunState::Cancelled)] {
            stored(&runs, run);
            runs.end(run, state, 200, &serde_json::json!(null));
            let read_back = runs.by_run(run).unwrap();
            assert_eq!(read_back.ended.as_ref().map(|ended| ended.state), Some(state), "{run}");
            assert_eq!(read(&runs, &read_back, true)["state"], state.word(), "{run}");
            let word: String = runs.store.lock().unwrap().query_row("select ended_state from durable_runs where run = ?1", params![run], |row| row.get(0)).unwrap();
            assert_eq!(word, state.word(), "stored in the run's own word");
        }
        // An older release's record of a run that returned its declared
        // error, as that release wrote it.
        stored(&runs, "old");
        runs.store
            .lock()
            .unwrap()
            .execute(
                "update durable_runs set ended_state = 'failed', result_status = 422, result_body = ?2, expires_at_ms = ?3 where run = ?1",
                params!["old", serde_json::json!({"tag": "err", "err": {"card": 0}}).to_string(), (super::super::epoch_ms() + 60_000) as i64],
            )
            .unwrap();
        let old = runs.by_run("old").unwrap();
        assert_eq!(read(&runs, &old, true)["state"], "failed", "an older record is read as it was written");
    }
}
