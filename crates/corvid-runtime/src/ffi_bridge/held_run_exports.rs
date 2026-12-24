//! A held request, run again by a built server's runner once a reviewer
//! approved it.
//!
//! The runner that answers `POST /__approvals/<id>/approve` decides through
//! `crate::approval_decisions::approve`, the code `corvid serve` decides
//! with. That code awaits the held request's run and then records the
//! decision. A compiled handler runs inside the runner's own `main`, which
//! it cannot call back into, so the runner starts itself again for the run,
//! with [`HELD_RUN_ENV`] set and the held request on standard input
//! (`docs/proposals/native-callers.md`, "How the runner decides").
//!
//! In that run each argument the handler reads, where a request reads its
//! path, query, body, caller or an action's input, is the next held
//! argument, decoded through the parameter's own plan. Its `approve`
//! statements are decided by the one-call approver
//! (`crate::granted_approval`), and what that approver saw is said on
//! standard error after each one, so a run that stops still tells its
//! parent. Its answer is printed as one [`HeldOutcome`] line.
//!
//! A run asked only to check the held arguments decodes them all and ends
//! before the handler runs: the program can have changed since the
//! request was held.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::route_runner_exports::{stop, RouteTable};
use crate::granted_approval::{Call, GrantedApprover, NotGranted};

/// Set, to `1`, on a runner started to run a held request.
pub const HELD_RUN_ENV: &str = "CORVID_HELD_RUN";

/// The line on standard error that says what the one-call approver saw.
pub const GRANT_LINE: &str = "corvid-grant: ";

/// The line on standard error that says what a held request's run spent on
/// models (`crate::activity::RunCost`), written as the process ends,
/// however it ends, so the runner that started it can charge the request.
pub const SPENT_LINE: &str = "corvid-spent: ";

/// The held request a run is started with, on one line of standard input.
#[derive(Serialize, Deserialize)]
pub struct HeldRun {
    /// The handler the request calls.
    pub handler: String,
    /// Its arguments, in order, as public JSON.
    pub arguments: Vec<Value>,
    /// The calls reviewers approved, as `(label, arguments)`, in order:
    /// the steps of the request approved so far, the last the one just
    /// approved. Empty for a run that only checks the arguments.
    #[serde(default)]
    pub granted: Vec<Call>,
    /// The id a next step the run reaches is queued under.
    #[serde(default)]
    pub next_id: String,
    /// Only check that every argument still reads, then end.
    #[serde(default)]
    pub check: bool,
    /// The kept file of a held upload argument, checked against its
    /// SHA-256 by the runner that started this run
    /// (`crate::kept_uploads`). The argument's content stands for it.
    #[serde(default)]
    pub kept: Vec<crate::kept_uploads::KeptFile>,
    /// The key of what the request did (`crate::held_record`), so the run
    /// is served it and does nothing before its last approved step again.
    /// `None` for a request held by a release that kept no record.
    #[serde(default)]
    pub record_key: Option<String>,
}

/// What a held run printed when it answered.
#[derive(Serialize, Deserialize)]
pub struct HeldOutcome {
    /// The handler's answer, as public JSON.
    pub answered: Value,
    /// Whether the answer is an error the handler returned.
    pub returned_error: bool,
    /// The refusal a page was returned with (`return status 422 <page>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_status: Option<u16>,
}

/// What a check run printed.
#[derive(Serialize, Deserialize)]
pub struct HeldCheck {
    /// Why the held arguments no longer read, or `None` when they all do.
    pub changed: Option<String>,
}

/// What the approver of granted steps saw, on a [`GRANT_LINE`].
#[derive(Serialize, Deserialize, Default)]
pub struct GrantSeen {
    /// How many of the granted steps were reached and answered.
    pub answered: usize,
    /// An `approve` that was not the step expected: `(label, arguments)`,
    /// and the step that was expected.
    pub not_granted: Option<(Call, Call)>,
    /// The `approve` reached after every granted step: the next step.
    pub next: Option<Call>,
    /// The role the next step's `approve` names with `by`, which decides it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_role: Option<String>,
    /// A call reached before the last granted step that the request's
    /// record does not hold, so it was not made.
    #[serde(default)]
    pub work_changed: Option<String>,
}

impl GrantSeen {
    fn of(granted: &GrantedApprover) -> Self {
        let not_granted = granted.not_granted().map(|NotGranted::Other { label, arguments, expected }| ((label, arguments), expected));
        Self { answered: granted.answered(), not_granted, next: granted.next_step(), next_role: granted.next_step_role(), work_changed: granted.work_changed() }
    }

    /// The same as the approver the run saw, for the decision.
    pub fn onto(&self, granted: &GrantedApprover) {
        let not_granted = self.not_granted.clone().map(|((label, arguments), expected)| NotGranted::Other { label, arguments, expected });
        granted.settle(self.answered, not_granted, self.next.clone());
        granted.settle_next_role(self.next_role.clone());
        if let Some(call) = &self.work_changed {
            granted.refuse_changed_work(call.clone());
        }
    }
}

struct Running {
    arguments: Mutex<VecDeque<Value>>,
    granted: Option<Arc<GrantedApprover>>,
    check: bool,
    record_key: Option<String>,
}

static RUNNING: OnceLock<Running> = OnceLock::new();

/// Whether this run is a held request's.
pub(super) fn running() -> bool {
    RUNNING.get().is_some()
}

/// The approver a held run's `approve` statements are decided by.
pub(super) fn granted() -> Option<Arc<GrantedApprover>> {
    RUNNING.get().and_then(|running| running.granted.clone())
}

/// The record an approved step's run is bound to, with the approver of its
/// granted steps: none for a run that only checks the held arguments, or
/// for a request held by a release that kept no record.
pub(super) fn approved_record() -> Option<(String, Arc<GrantedApprover>)> {
    let running = RUNNING.get().filter(|running| !running.check)?;
    Some((running.record_key.clone()?, running.granted.clone()?))
}

/// Say what the one-call approver has seen so far.
pub(super) fn tell_grant() {
    if let Some(granted) = granted() {
        let seen = serde_json::to_string(&GrantSeen::of(&granted)).unwrap_or_default();
        eprintln!("{GRANT_LINE}{seen}");
    }
}

/// Read the held request from standard input, when this run is one, and
/// give the position of the entry whose handler it calls.
pub(super) fn select(table: &RouteTable) -> Option<usize> {
    if std::env::var(HELD_RUN_ENV).ok().as_deref() != Some("1") {
        return None;
    }
    let mut line = String::new();
    {
        use std::io::BufRead;
        std::io::stdin().lock().read_line(&mut line).unwrap_or_else(|error| stop(format!("the held request could not be read: {error}")));
    }
    let held: HeldRun = serde_json::from_str(line.trim()).unwrap_or_else(|error| stop(format!("the held request does not read: {error}")));
    let route = table
        .held_entry(&held.handler)
        .unwrap_or_else(|| stop(format!("internal compiler error: no entry behind `@approval` calls `{}`", held.handler)));
    let check = held.check;
    let mut kept = held.kept.into_iter();
    if let Some(file) = kept.next() {
        if kept.next().is_some() {
            stop("internal compiler error: a held request names two kept uploads, and a route takes one".into());
        }
        super::upload_route_exports::hold_kept(file);
    }
    if check && held.arguments.is_empty() {
        print_line(&HeldCheck { changed: None });
        super::process_end::end_process(0);
    }
    if !check {
        extern "C" {
            /// The C library's hook for the end of a process, which every
            /// end of a run reaches (`process_end::end_process`, and the
            /// return from `main`).
            fn atexit(callback: extern "C" fn()) -> i32;
        }
        // SAFETY: registers a plain function with the C library.
        unsafe { atexit(say_spent) };
    }
    let granted = (!held.granted.is_empty()).then(|| Arc::new(GrantedApprover::steps(held.granted, held.next_id)));
    let record_key = held.record_key;
    if RUNNING.set(Running { arguments: Mutex::new(held.arguments.into()), granted, check, record_key }).is_err() {
        stop("internal compiler error: a held request was read twice".into());
    }
    Some(route)
}

/// The next held argument, decoded through its parameter's plan, when this
/// run is a held request's.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` describe the parameter's type.
pub(super) unsafe fn next_argument(plan: *const u8, plan_len: i64, typeinfos: *const *const c_void) -> Option<i64> {
    let running = RUNNING.get()?;
    let (next, last) = {
        let mut arguments = running.arguments.lock().unwrap();
        let next = arguments.pop_front();
        (next, arguments.is_empty())
    };
    let Some(json) = next else {
        changed("the handler now takes more arguments than were held".into())
    };
    let bits = match unsafe { super::typed_json::native_value_from_json_checked(&json, plan, plan_len, typeinfos) } {
        Ok(bits) => bits,
        Err(why) => changed(format!("a held argument no longer reads: {why}")),
    };
    if running.check && last {
        print_line(&HeldCheck { changed: None });
        super::process_end::end_process(0);
    }
    Some(bits)
}

/// Say what this held run spent on models, as its process ends: answered,
/// failed, stopped at its next step or refused as changed, each spent what
/// its model calls cost.
extern "C" fn say_spent() {
    let spent = serde_json::to_string(&super::action_endpoint_exports::this_runs_cost()).unwrap_or_default();
    eprintln!("{SPENT_LINE}{spent}");
}

/// The held arguments no longer read: said, and the run ends before the
/// handler runs.
fn changed(why: String) -> ! {
    print_line(&HeldCheck { changed: Some(why) });
    super::process_end::end_process(0)
}

/// The handler answered: its answer, printed for the runner that started
/// this run, with what the approver saw.
pub(super) fn answered(answer: Value, returned_error: bool, page_status: Option<u16>) {
    tell_grant();
    print_line(&HeldOutcome { answered: answer, returned_error, page_status });
}

fn print_line(value: &impl Serialize) {
    use std::io::Write;
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", serde_json::to_string(value).unwrap_or_default());
    let _ = out.flush();
}
