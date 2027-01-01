//! A route runner's request that reaches `approve`.
//!
//! Under `corvid serve`, a request to a route or action behind `@approval` runs until
//! its `approve`. The approval is then queued for a reviewer, the request
//! is held, and the caller is answered `202` with the address to poll. A
//! built server's runner does the same here, into the same queue and the
//! same held-request store, from the same code
//! (`queue_approver`, `held_requests`, `approval_answers`), so either
//! server can decide what the other queued.
//!
//! A request with no verified caller has nobody to queue for. Its
//! `approve` is refused, and it is answered `403 approval_required`.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::sync::{Arc, Mutex};

use serde::Deserialize;
use serde_json::Value;

use super::route_runner_exports::{request, stop};
use crate::approval_decider::ApprovalDecider;
use crate::approval_queue::{approval_store_in, ApprovalQueueRuntime};
use crate::approvals::{Approver, ProgrammaticApprover};
use crate::held_requests::HeldRequestStore;
use crate::kept_uploads::{Content, KeptUploads};
use crate::queue_approver::{ApprovalQueuePolicy, ApprovalRequester, QueueApprover};
use crate::request_run::{RunStart, StartedRun};
use crate::RuntimeError;

/// What an entry behind `@approval` declares: its handler, and the policy
/// its source wrote.
#[derive(Deserialize)]
pub(super) struct ApprovalEntry {
    /// The handler the held request runs.
    handler: String,
    policy: corvid_ast::ApprovalSpec,
    /// Whether the handler answers a page.
    #[serde(default)]
    page: bool,
    /// How many arguments the handler takes, all held.
    #[serde(default)]
    arguments: usize,
}

impl ApprovalEntry {
    /// The handler a held request for this entry runs.
    pub(super) fn handler(&self) -> &str {
        &self.handler
    }

    /// Whether the handler answers a page.
    pub(super) fn page(&self) -> bool {
        self.page
    }

    /// The `@approval` policy its source wrote.
    pub(super) fn policy(&self) -> &corvid_ast::ApprovalSpec {
        &self.policy
    }

    /// How many arguments the handler takes.
    pub(super) fn arguments(&self) -> usize {
        self.arguments
    }
}

/// One of the handler's arguments, as it will be held: its public JSON,
/// and whether it is an upload, whose file is kept when the request is
/// held (`crate::kept_uploads`).
struct HeldArgument {
    json: Value,
    upload: bool,
}

/// The handler's arguments, in order, as they will be held.
static HELD_ARGUMENTS: Mutex<Vec<HeldArgument>> = Mutex::new(Vec::new());

/// Keep one of the handler's arguments, as the public JSON of its type,
/// for the request to be held with if it reaches `approve`. Called once
/// per argument, in order, before the handler runs.
///
/// # Safety
/// `value` must be a live value, and `plan`, `plan_len` and `typeinfos`
/// describe its type, as for `corvid_json_decode_typed`.
#[no_mangle]
pub unsafe extern "C" fn corvid_route_hold_argument(value: i64, plan: *const u8, plan_len: i64, typeinfos: *const *const std::ffi::c_void) -> i64 {
    // SAFETY: the caller promises a live `value` and a plan of its type.
    let json = unsafe { super::typed_json::native_value_to_json(value, plan, plan_len, typeinfos) }
        .unwrap_or_else(|reason| stop(format!("an argument of a request that can wait for approval has no public JSON form: {reason}")));
    // SAFETY: as above.
    let upload = unsafe { super::typed_json::plan_reads_an_upload(plan, plan_len) };
    HELD_ARGUMENTS.lock().unwrap().push(HeldArgument { json, upload });
    0
}

/// The request's input as its identity names it
/// (`crate::queue_approver::request_identity`): each argument as it will
/// be held, an upload as its recording form, never its bytes.
fn identity_input() -> Result<Vec<Value>, String> {
    HELD_ARGUMENTS
        .lock()
        .unwrap()
        .iter()
        .map(|argument| if argument.upload { crate::kept_uploads::recording_form(&argument.json, &upload_sha256(&argument.json)?) } else { Ok(argument.json.clone()) })
        .collect()
}

/// The SHA-256 of the upload whose record is `record`: the one computed
/// while a file held on disk arrived, or the digest of the content the
/// record holds.
fn upload_sha256(record: &Value) -> Result<String, String> {
    let [.., bytes] = corvid_types::UPLOAD_FIELDS;
    let content = record.get(bytes).and_then(Value::as_str).unwrap_or_default();
    if let (true, Some(file)) = (content.is_empty(), super::upload_route_exports::held()) {
        return Ok(file.sha256_hex().to_string());
    }
    let content = corvid_crypto::Bytes::from_base64_url(content).map_err(|error| format!("an upload's content does not read: {error}"))?;
    Ok(crate::upload_reading::upload_sha256_hex(&content))
}

/// The environment variable that asks the runner whether it can keep an
/// upload for approval.
pub const KEPT_UPLOADS_CHECK_ENV: &str = "CORVID_KEPT_UPLOADS_CHECK";

/// Whether the kept-uploads folder can be made private, for the server's
/// check before it listens ([`KEPT_UPLOADS_CHECK_ENV`]), after removing
/// the files a stopped server kept and never came to hold: ends the run.
pub(super) fn check_kept_when_asked() {
    if std::env::var(KEPT_UPLOADS_CHECK_ENV).ok().as_deref() != Some("1") {
        return;
    }
    super::state::not_a_run();
    let dir = data_dir();
    KeptUploads::open(&dir).unwrap_or_else(|problem| stop(format!("this server keeps uploads for approval, but {problem}")));
    HeldRequestStore::open(&dir).unwrap_or_else(|problem| stop(format!("the held requests did not open: {problem}"))).sweep_kept();
    super::process_end::end_process(0)
}

/// The arguments as they are held: an upload's file kept beside the held
/// store first, and the upload held by its checksum, never its bytes.
/// When one cannot be kept, the files already kept are deleted.
fn kept(dir: &std::path::Path, arguments: Vec<HeldArgument>) -> Result<Vec<Value>, String> {
    if !arguments.iter().any(|argument| argument.upload) {
        return Ok(arguments.into_iter().map(|argument| argument.json).collect());
    }
    let kept = KeptUploads::open(dir)?;
    let mut held = Vec::new();
    for argument in arguments {
        let keeping = if argument.upload { keep(&kept, &argument.json) } else { Ok(argument.json) };
        match keeping {
            Ok(json) => held.push(json),
            Err(error) => {
                held.iter().filter_map(crate::kept_uploads::kept_name).for_each(|name| kept.delete(name));
                return Err(error);
            }
        }
    }
    Ok(held)
}

/// Keep the upload whose record is `record`: the file this run holds on
/// disk, moved in with the SHA-256 computed while it arrived, or the
/// content the record holds.
fn keep(kept: &KeptUploads, record: &Value) -> Result<Value, String> {
    let [.., bytes] = corvid_types::UPLOAD_FIELDS;
    let content = record.get(bytes).and_then(Value::as_str).unwrap_or_default();
    if let (true, Some(file)) = (content.is_empty(), super::upload_route_exports::held()) {
        return kept.keep(record, Content::File { path: file.path(), sha256: file.sha256_hex() });
    }
    let content = corvid_crypto::Bytes::from_base64_url(content).map_err(|error| format!("an upload's content does not read: {error}"))?;
    kept.keep(record, Content::Bytes(content.as_slice()))
}

/// The data directory the queue and the held requests are kept in.
pub(super) fn data_dir() -> std::path::PathBuf {
    crate::data_dir::from_environment()
        .unwrap_or_else(|error| stop(error))
        .unwrap_or_else(|| stop("an approval is queued under CORVID_SERVE_DATA_DIR, which is not set".into()))
}

/// The approver a route runner's request decides `approve` by: the queue,
/// for a verified caller of an entry behind `@approval`; otherwise one
/// that refuses, as `corvid serve`'s does.
pub(super) fn approver(label: &str) -> Arc<dyn Approver> {
    match queue_approver(label) {
        Some(queued) => Arc::new(queued),
        None => Arc::new(ProgrammaticApprover::always_no()),
    }
}

/// The queue's approver for this request, named as `corvid serve` names
/// it, for a verified caller of an entry behind `@approval`; `None` for
/// any other request. The one builder [`approver`] and
/// [`corvid_route_join_waiting`] both use.
fn queue_approver(label: &str) -> Option<QueueApprover> {
    let request = request();
    let (Some(caller), Some(entry)) = (&request.caller, request.approval_entry()) else { return None };
    let queue = ApprovalQueueRuntime::open(approval_store_in(&data_dir())).unwrap_or_else(|error| stop(format!("the approval queue did not open: {error}")));
    let requester = ApprovalRequester { actor_id: caller.actor.id.clone(), tenant_id: caller.actor.tenant_id.clone() };
    let policy = ApprovalQueuePolicy {
        route: label.to_string(),
        required_role: entry.policy.role.clone(),
        risk_level: entry.policy.risk.clone(),
        data_class: entry.policy.data.clone(),
        expires_in_ms: entry.policy.expires_ms,
        max_cost_usd: entry.policy.max_cost_usd,
        irreversible: entry.policy.irreversible,
    };
    // The same request asked again while its approval waits joins it,
    // named as `corvid serve` names it.
    let input = identity_input().unwrap_or_else(|reason| stop(format!("the request could not be named for its approval: {reason}")));
    let identity = crate::queue_approver::request_identity(label, &caller.actor.id, &input);
    Some(QueueApprover::new(Arc::new(queue), requester, policy).for_request(identity))
}

/// Before the handler of a request that can wait for approval runs, once
/// its arguments are held, its run is started
/// (`crate::request_run::start`, as `corvid serve` starts it). When the
/// same request already waits, it joins that approval and is answered
/// `202` as its run would have been, and nothing runs, so nothing the
/// handler does before its `approve` is done a second time. When the same
/// request is running now, in another of the server's processes, this one
/// waits and asks again, and joins the approval that run reaches. Nothing
/// is held and no upload is kept for a joined request. Returns 0 when the
/// handler runs; the request is then reserved for this run until the
/// process ends, after it is answered ([`end_run_at_exit`]).
#[no_mangle]
pub extern "C" fn corvid_route_join_waiting() -> i64 {
    // A held request's own run is the approval's, never a new request.
    if super::held_run_exports::running() {
        return 0;
    }
    let Some(queued) = queue_approver(request().label()) else { return 0 };
    let dir = data_dir();
    // This process is the run's runner: its lock tells another process
    // whether the run is still alive.
    let runner = Arc::new(ApprovalDecider::open(&dir).unwrap_or_else(|problem| stop(format!("the request's run could not be started: {problem}"))));
    loop {
        match crate::request_run::start(&queued, &runner, Some(&dir)) {
            RunStart::Run(started) => {
                if let Some(started) = started {
                    *STARTED.lock().unwrap() = Some(started);
                    // SAFETY: registers a plain function with the C library.
                    unsafe { atexit(end_run_at_exit) };
                }
                return 0;
            }
            RunStart::Wait => std::thread::sleep(crate::request_run::ASK_AGAIN_AFTER),
            RunStart::Stop(joined @ RuntimeError::ApprovalQueued { .. }) => {
                let failure = answer(joined);
                stop(format!("the request could not join its waiting approval: {failure}"))
            }
            RunStart::Stop(failure) => stop(format!("the request could not join its waiting approval: {failure}")),
        }
    }
}

/// This process's run of its request, reserved until the process ends.
static STARTED: Mutex<Option<StartedRun>> = Mutex::new(None);

extern "C" {
    /// The C library's hook for the end of a process, which every end of
    /// a run reaches (`process_end::end_process`, and the return from
    /// `main`).
    fn atexit(callback: extern "C" fn()) -> i32;
}

/// End this process's run of its request when the process ends, after
/// the request was answered and, if it reached `approve`, held: the same
/// request waiting in another process then joins that approval, and finds
/// the request held with what this run did. Statics are never dropped, so
/// the run is ended here; a process killed before this leaves its row
/// naming a runner whose lock is free, which the next run takes over.
extern "C" fn end_run_at_exit() {
    if let Ok(mut started) = STARTED.lock() {
        drop(started.take());
    }
}

/// Answer the caller of a request whose `approve` did not pass, and end
/// the run: `202` when its approval was queued, with the request held;
/// `403 approval_required` when it was refused. Any other failure is
/// handed back.
pub(super) fn answer(failure: RuntimeError) -> RuntimeError {
    match failure {
        RuntimeError::ApprovalQueued { approval_id } => {
            let handler = request().approval_entry().map(|entry| entry.handler.clone()).unwrap_or_default();
            let arguments = std::mem::take(&mut *HELD_ARGUMENTS.lock().unwrap());
            // An entry whose request could not be stored is refused at
            // build, so a failure here is the store itself. The approval
            // then answers `409` when decided, and the log says why. An
            // upload's file is kept before the row naming it is written.
            let dir = data_dir();
            // A request asked again joined the approval of the one that
            // waits; that request is held already, with its file and its
            // last failure, and this one's file is never kept.
            let joined = HeldRequestStore::open(&dir).and_then(|store| store.get(&approval_id)).is_ok_and(|held| held.is_some());
            let holding = if joined {
                Ok(())
            } else {
                kept(&dir, arguments).and_then(|arguments| {
                    let names: Vec<String> = arguments.iter().filter_map(crate::kept_uploads::kept_name).map(str::to_string).collect();
                    // Named with what its first run did, so each approved
                    // step's run does none of it again.
                    let record = super::held_record_exports::first_run_key();
                    HeldRequestStore::open(&dir)
                        .and_then(|store| store.hold_with_record(&approval_id, &handler, arguments, record))
                        .inspect(|()| super::held_record_exports::held())
                        .inspect_err(|_| {
                            if let Ok(kept) = KeptUploads::open(&dir) {
                                names.iter().for_each(|name| kept.delete(name));
                            }
                        })
                })
            };
            if let Err(error) = holding {
                say!("corvid: could not hold the request for approval `{approval_id}`: {error}");
            }
            // An action's call is recorded for its person as waiting.
            super::action_endpoint_exports::waits_for_approval(&approval_id);
            super::route_runner_exports::answer_envelope_at(
                202,
                Some(crate::approval_answers::poll_address(&approval_id)),
                crate::approval_answers::queued(&approval_id),
            )
        }
        RuntimeError::ApprovalDenied { .. } => super::route_runner_exports::answer_envelope(403, crate::approval_answers::required()),
        other => other,
    }
}
