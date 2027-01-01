//! Arms of compiled code that run at once, as coroutines on the native
//! thread (native parallel arms NP-2; see
//! `docs/proposals/native-parallel-arms.md`).
//!
//! The native heap is single-threaded, and what a `parallel:` block or a
//! fan-out needs is overlapped waiting, not parallel computation. So each
//! arm runs on a stack of its own, on the one native thread, and every
//! wait goes through [`wait`]:
//!
//! - outside an arm, [`wait`] blocks on the future, as native code always
//!   has;
//! - on an arm, it hands the future to the scheduler and suspends the arm.
//!   The scheduler resumes some other arm, and when every running arm is
//!   waiting, it waits for the first of their futures to finish and resumes
//!   that arm with the answer.
//!
//! Computation never overlaps, so the heap is never touched by two arms at
//! once. The collector finds its roots by trial deletion, not by walking
//! stacks, so a suspended arm's values are held like any other.
//!
//! Groups nest: an arm can run a group of its own. That group's scheduler
//! waits through [`wait`] too, so while its arms all wait, it suspends the
//! arm it runs on, and the arms outside keep going.
//!
//! What compiled code reads through the thread's own slots and belongs to
//! one arm is swapped in while the arm runs ([`ArmContext`]): its
//! `try ... timeout` deadlines and the outage it is unwinding, the
//! observation stacks its agents push and pop, the runtime whose tracer
//! writes its own trace buffer, and its gate.
//!
//! The rules (which failure is the group's, cancellation, the records) are
//! `crate::parallel_group`'s; this is only the scheduling.

#![deny(clippy::undocumented_unsafe_blocks)]

use super::outage::{swap_arm_slots, ArmSlots, HeldOutage};
use super::state::swap_arm_runtime;
use crate::observation_handles::{exchange_arm_observations, ArmObservations, Spend};
use crate::parallel_group::ArmGate;
use crate::Runtime;
use corosensei::stack::DefaultStack;
use corosensei::{Coroutine, CoroutineResult, Yielder};
use futures::stream::{FuturesUnordered, StreamExt};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};
use std::sync::Arc;

/// The size of each arm's stack. It is reserved as virtual memory, with a
/// guard page below it, so an arm that recurses too deep stops the program
/// loudly instead of writing into another arm's stack. It is the stack the
/// runtime's own work is done on (`work_stack`), so an arm has what a
/// program outside a `parallel:` block has.
pub const ARM_STACK_BYTES: usize = super::work_stack::WORK_STACK_BYTES;

/// The answer to the wait an arm suspended on, type-erased for the trip
/// through the scheduler. The first resume of an arm carries `()`.
pub(crate) type Answer = Box<dyn Any>;
/// What an arm waits on.
pub(crate) type Waiting = Pin<Box<dyn Future<Output = Answer>>>;
type ArmYielder = Yielder<Answer, Waiting>;

thread_local! {
    /// The yielder of the arm running now on this thread; null when the
    /// code running is not an arm.
    static CURRENT: Cell<*const ArmYielder> = const { Cell::new(std::ptr::null()) };
    /// The gate of the arm running now on this thread, which every tool call
    /// it makes asks, and which a group it starts runs inside.
    static CURRENT_GATE: RefCell<Option<Arc<ArmGate>>> = const { RefCell::new(None) };
}

/// The gate of the arm running now on this thread, if the code running is
/// an arm.
pub fn current_gate() -> Option<Arc<ArmGate>> {
    CURRENT_GATE.with(|gate| gate.borrow().clone())
}

/// Make `gate`, a run's own gate, the gate of the code running now on this
/// thread: the run's own code, outside any arm. Every tool and model call
/// it makes then asks it, and a group it starts runs inside it, as on the
/// interpreter, so a person who cancels the run stops it at its next call
/// (`run_progress_exports::follow`).
pub(crate) fn set_run_gate(gate: Arc<ArmGate>) {
    CURRENT_GATE.with(|current| *current.borrow_mut() = Some(gate));
}

/// Asked before every tool call native code makes, with whether the tool is
/// reversible. With no gate it always says go on. Otherwise it asks the
/// gate of the code running: an arm its group cancelled, or a run its
/// person cancelled, stops here, before the effect, unless it is past a
/// non-reversible step. A stopped arm gets a cancellation held in its own
/// slot, and the caller returns zero bits, so it unwinds by ordinary early
/// returns; the run's own code stops there ([`stop_call`]).
pub fn before_tool_call(tool: &str, reversible: bool) -> bool {
    let Some(gate) = current_gate() else { return true };
    if gate.before_dispatch(reversible).is_ok() {
        return true;
    }
    stop_call(not_called(&format!("`{tool}` was not called"), gate.stop_cause()));
    false
}

/// Asked before every model call native code makes: a run its person
/// cancelled, or an arm its group cancelled, makes no further model call,
/// as on the interpreter. A model call undoes nothing, so it never crosses
/// a gate. A stopped call stops as a tool call's does ([`stop_call`]).
pub fn before_model_call(prompt: &str) -> bool {
    let Some(gate) = current_gate() else { return true };
    let Some(cause) = gate.stop_cause() else { return true };
    stop_call(not_called(&format!("the model was not asked `{prompt}`"), Some(cause)));
    false
}

/// Stop the code running now at a call its gate refused. An arm unwinds to
/// its top by a cancellation held in its own slot. The run's own code
/// stops there, as at any call that fails outside a `try`: the program
/// ends, answering its route as the reason requires, so a run its person
/// cancelled answers the cancelled result (`route_runner_exports::answer_stop`).
pub(crate) fn stop_call(message: String) {
    if CURRENT.with(Cell::get).is_null() {
        super::outage::stop_program(&message, None);
    }
    super::outage::hold_cancellation(message);
}

/// The line a call its gate stopped is held with: what was not done, and
/// why, in the interpreter's words for the person's cancel.
fn not_called(what: &str, cause: Option<crate::parallel_group::StopCause>) -> String {
    match cause {
        Some(crate::parallel_group::StopCause::PersonStopped) => format!("corvid: {what}: {}", crate::activity::PERSON_STOPPED),
        _ => format!("corvid: {what}: a parallel arm beside this one failed"),
    }
}

/// Whether the code running now is on a coroutine whose waits suspend it:
/// a parallel arm, or a streaming agent's body, whose waits its reader
/// waits for. Off one, [`wait`] blocks the thread, and nothing else runs
/// until the future finishes.
pub(crate) fn on_an_arm() -> bool {
    !CURRENT.with(Cell::get).is_null()
}

/// Waits for `future`: on an arm, by suspending the arm until the scheduler
/// has the answer, and anywhere else by blocking on `handle`. Every wait in
/// native code goes through here, so that an arm that waits always lets the
/// others run.
pub fn wait<'a, T: 'static>(handle: &tokio::runtime::Handle, future: impl Future<Output = T> + 'a) -> T {
    let current = CURRENT.with(Cell::get);
    if current.is_null() {
        // Boxed first, so what is carried to the work stack is a pointer
        // and not the whole future, which can be larger than a small
        // caller's stack.
        let future = Box::pin(future);
        let waited = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || super::work_stack::on_work_stack(move || handle.block_on(future))));
        return match waited {
            Ok(answer) => answer,
            // The runtime went because another thread is ending the
            // process: hold, as unwinding into the compiled program's
            // frames would abort it before that end's status (`process_end`).
            Err(panic) => {
                super::process_end::hold_if_ended_elsewhere();
                std::panic::resume_unwind(panic)
            }
        };
    }
    // SAFETY: `CURRENT` holds the yielder of the arm running now, set by
    // `resume` for exactly as long as that arm runs; the arm is running,
    // because this code is running on its stack.
    let yielder = unsafe { &*current };
    let borrowed: Pin<Box<dyn Future<Output = Answer> + 'a>> = Box::pin(async move { Box::new(future.await) as Answer });
    // SAFETY: the future may borrow from this arm's frames (a model call's
    // prompt and arguments do), which outlive `'a` only while the arm is
    // suspended here. They are: the arm stays suspended until the scheduler
    // has driven this future to its answer and resumes the arm with it, and
    // the scheduler never drops an arm while its future is pending, because
    // `run_arms` declares its set of pending futures after its arms, so the
    // set is dropped first, on unwinding too.
    let waiting: Waiting = unsafe { std::mem::transmute::<Pin<Box<dyn Future<Output = Answer> + 'a>>, Waiting>(borrowed) };
    let answer = yielder.suspend(waiting);
    *answer
        .downcast::<T>()
        .unwrap_or_else(|_| unreachable!("an arm is resumed with the answer to the future it suspended on"))
}

/// Suspends the coroutine running now with a future that never finishes,
/// and returns what it is resumed with: how a generator stream's body hands
/// out an item (`generator_stream`). Its resumer never waits on the
/// future; it reads the item and resumes the body with `()`, or with a
/// cancellation when the stream is let go. `None` when the code running is
/// not on a coroutine.
pub(crate) fn suspend_for_item() -> Option<Answer> {
    let current = CURRENT.with(Cell::get);
    if current.is_null() {
        return None;
    }
    // SAFETY: as in `wait`: the yielder belongs to the coroutine running
    // now, on whose stack this code runs.
    let yielder = unsafe { &*current };
    let never: Waiting = Box::pin(std::future::pending::<Answer>());
    Some(yielder.suspend(never))
}

/// One arm to run: what it does, and what it runs with.
pub struct ArmBody<R> {
    run: Box<dyn FnOnce() -> R>,
    runtime: Option<Arc<Runtime>>,
    gate: Option<Arc<ArmGate>>,
}

impl<R> ArmBody<R> {
    pub fn new(run: impl FnOnce() -> R + 'static) -> Self {
        Self { run: Box::new(run), runtime: None, gate: None }
    }

    /// The runtime the bridge hands out while the arm runs: one whose
    /// tracer writes the arm's own trace buffer.
    pub fn with_runtime(mut self, runtime: Arc<Runtime>) -> Self {
        self.runtime = Some(runtime);
        self
    }

    /// The gate every tool call the arm makes asks.
    pub fn with_gate(mut self, gate: Arc<ArmGate>) -> Self {
        self.gate = Some(gate);
        self
    }
}

/// How one arm ended: its value, the outage it was unwinding, if any, and
/// what it spent.
pub struct ArmEnded<R> {
    pub value: R,
    /// The outage the arm returned unwinding, whole, which its group reports
    /// as that arm's failure and raises in the code that started it.
    pub(crate) failure: Option<HeldOutage>,
    /// Its model calls' tokens and cost, which its group charges to the
    /// code that started it, at the join.
    pub spend: Spend,
    /// Whether the arm returned unwinding a cancellation: its gate stopped
    /// it before a tool call because a sibling failed.
    pub cancelled: bool,
}

impl<R> ArmEnded<R> {
    /// The message of the outage the arm returned unwinding, if any.
    pub fn outage(&self) -> Option<&str> {
        self.failure.as_ref().map(HeldOutage::message)
    }
}

/// What belongs to one arm while it runs, held here while it does not.
struct ArmContext {
    slots: ArmSlots,
    runtime: Option<Arc<Runtime>>,
    gate: Option<Arc<ArmGate>>,
    /// The `@approval` risks of the actions it runs inside
    /// (`declared_risk`), starting with those of the code that started it.
    risks: Vec<String>,
}

impl ArmContext {
    /// Puts `self` in place of the running code's own, and returns those.
    fn swap_in(self) -> Self {
        Self {
            slots: swap_arm_slots(self.slots),
            runtime: swap_arm_runtime(self.runtime),
            gate: CURRENT_GATE.with(|gate| std::mem::replace(&mut *gate.borrow_mut(), self.gate)),
            risks: super::declared_risk::swap(self.risks),
        }
    }
}

/// An arm's observation stacks and agent frames, shared between the arm and
/// the call it waits on. A model call records its usage, and a traced call
/// writes events that nest under the arm's agents, while its future is
/// polled, which happens in the scheduler's wait rather than on the arm, so
/// the arm's stacks must be in place for each poll of its call as well as
/// while the arm runs.
struct ArmStacks {
    observations: ArmObservations,
    frames: crate::agent_frames::NativeFrames,
}

type SharedObservations = Rc<RefCell<ArmStacks>>;

/// Runs `f` with `observations` in place of the running code's own.
fn with_observations<T>(observations: &SharedObservations, f: impl FnOnce() -> T) -> T {
    let mut held = observations.borrow_mut();
    exchange_arm_observations(&mut held.observations);
    crate::agent_frames::exchange_native_frames(&mut held.frames);
    let out = f();
    crate::agent_frames::exchange_native_frames(&mut held.frames);
    exchange_arm_observations(&mut held.observations);
    out
}

/// An arm's pending call, polled with the arm's observation stacks in
/// place, so the usage it records is the arm's.
pub(crate) struct PolledAsArm {
    observations: SharedObservations,
    call: Waiting,
}

impl Future for PolledAsArm {
    type Output = Answer;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Answer> {
        let this = self.get_mut();
        let observations = this.observations.clone();
        with_observations(&observations, || this.call.as_mut().poll(cx))
    }
}

pub(crate) struct Arm<R> {
    coroutine: Coroutine<Answer, Waiting, R, DefaultStack>,
    /// The arm's yielder, written by the arm when it first runs.
    yielder: Rc<Cell<*const ArmYielder>>,
    /// The arm's own context while it is not running.
    context: Option<ArmContext>,
    /// The arm's observation stacks, in place while it runs and while its
    /// call is polled.
    observations: SharedObservations,
}

impl<R: 'static> Arm<R> {
    pub(crate) fn new(body: ArmBody<R>) -> Self {
        let ArmBody { run, runtime, gate } = body;
        let stack = DefaultStack::new(ARM_STACK_BYTES)
            .unwrap_or_else(|e| panic!("corvid: could not reserve a {ARM_STACK_BYTES}-byte stack for a parallel arm: {e}"));
        let yielder = Rc::new(Cell::new(std::ptr::null()));
        let own = yielder.clone();
        let coroutine = Coroutine::with_stack(stack, move |arm_yielder: &ArmYielder, _start: Answer| {
            own.set(arm_yielder as *const ArmYielder);
            CURRENT.with(|current| current.set(arm_yielder as *const ArmYielder));
            run()
        });
        let context = ArmContext { slots: ArmSlots::inherited(), runtime, gate, risks: super::declared_risk::inherited() };
        Self { coroutine, yielder, context: Some(context), observations: Rc::new(RefCell::new(ArmStacks {
            observations: ArmObservations::within_running(),
            frames: crate::agent_frames::NativeFrames::within_running(),
        })) }
    }

    /// Runs the arm until it waits or ends, with its own yielder and context
    /// in place, and puts the caller's back after.
    pub(crate) fn resume(&mut self, input: Answer) -> CoroutineResult<Waiting, R> {
        let outer_yielder = CURRENT.with(|current| current.replace(self.yielder.get()));
        let outer = self.context.take().expect("a waiting arm holds its context").swap_in();
        let observations = self.observations.clone();
        let step = with_observations(&observations, || self.coroutine.resume(input));
        self.context = Some(outer.swap_in());
        CURRENT.with(|current| current.set(outer_yielder));
        step
    }
}

impl<R> Arm<R> {
    /// `call`, a future this arm suspended on, polled with the arm's
    /// observation stacks in place, so the usage it records is the arm's.
    pub(crate) fn polled_as_arm(&self, call: Waiting) -> PolledAsArm {
        PolledAsArm { observations: self.observations.clone(), call }
    }

    /// What the arm has spent so far.
    pub(crate) fn spend_so_far(&self) -> Spend {
        self.observations.borrow().observations.spend()
    }

    /// After the arm returned: what its gate stopped it with, when it
    /// returned unwinding a cancellation.
    pub(crate) fn stopped(&self) -> Option<String> {
        self.context.as_ref().and_then(|context| context.slots.cancellation()).map(str::to_string)
    }

    /// After the arm returned: the outage it returned unwinding, if any, and
    /// what it spent.
    pub(crate) fn ended(&mut self) -> (Option<HeldOutage>, Spend) {
        let context = self.context.as_mut().expect("an ended arm holds its context");
        let failure = context.slots.take_outage();
        (failure, self.observations.borrow().observations.spend())
    }
}

/// Runs `bodies` as arms, at most `limit` at a time, and returns how each
/// ended, in arm order: `None` for an arm that never started. After each
/// arm ends, `settle` is told its index and how it ended, and answers
/// whether further arms may start; once it says no, none does.
pub fn run_arms<R: 'static>(
    handle: &tokio::runtime::Handle,
    bodies: Vec<ArmBody<R>>,
    limit: usize,
    mut settle: impl FnMut(usize, &ArmEnded<R>) -> bool,
) -> Vec<Option<ArmEnded<R>>> {
    // Arms run inside the runtime's context, so a timer or connection an arm
    // builds before it waits on it finds the runtime, as it would on a
    // runtime thread. Only the outermost group enters it: a nested group's
    // guard would live on its arm's stack across suspensions, and tokio's
    // guards must be dropped in the order they were taken.
    let _in_runtime = tokio::runtime::Handle::try_current().is_err().then(|| handle.enter());
    let limit = limit.max(1);
    let mut ended: Vec<Option<ArmEnded<R>>> = bodies.iter().map(|_| None).collect();
    let mut arms: Vec<Option<Arm<R>>> = bodies.iter().map(|_| None).collect();
    let mut not_started: VecDeque<(usize, ArmBody<R>)> = bodies.into_iter().enumerate().collect();
    // Declared after `arms`, so it is dropped before them, on unwinding too:
    // a pending future may borrow from its suspended arm's frames (see
    // `wait`), and must never outlive that arm.
    let mut waiting: FuturesUnordered<Pin<Box<dyn Future<Output = (usize, Answer)>>>> = FuturesUnordered::new();
    let mut may_start = true;

    // Resumes arm `index` with `input`, and files what it did: a wait joins
    // `waiting`; an end is recorded, settled and its arm dropped.
    let mut step = |index: usize,
                    input: Answer,
                    arms: &mut Vec<Option<Arm<R>>>,
                    waiting: &mut FuturesUnordered<Pin<Box<dyn Future<Output = (usize, Answer)>>>>,
                    ended: &mut Vec<Option<ArmEnded<R>>>,
                    may_start: &mut bool| {
        let arm = arms[index].as_mut().expect("a resumed arm exists");
        match arm.resume(input) {
            CoroutineResult::Yield(future) => {
                let call = PolledAsArm { observations: arm.observations.clone(), call: future };
                waiting.push(Box::pin(async move { (index, call.await) }))
            }
            CoroutineResult::Return(value) => {
                let mut done = arms[index].take().expect("an ended arm exists");
                let context = done.context.as_mut().expect("an ended arm holds its context");
                let cancelled = context.slots.cancelled();
                let failure = context.slots.take_outage();
                let spend = done.observations.borrow().observations.spend();
                let result = ArmEnded { value, failure, spend, cancelled };
                if !settle(index, &result) {
                    *may_start = false;
                }
                ended[index] = Some(result);
            }
        }
    };

    loop {
        while may_start && waiting.len() < limit {
            let Some((index, body)) = not_started.pop_front() else { break };
            arms[index] = Some(Arm::new(body));
            step(index, Box::new(()), &mut arms, &mut waiting, &mut ended, &mut may_start);
        }
        if waiting.is_empty() {
            break;
        }
        // Every running arm is waiting: wait for the first to be answered.
        // This goes through `wait` too, so a group nested in an arm lets
        // the arms outside run meanwhile.
        let (set, next) = wait(handle, async move {
            let next = waiting.next().await;
            (waiting, next)
        });
        waiting = set;
        let (index, answer) = next.expect("a waiting arm's future is in the set");
        step(index, answer, &mut arms, &mut waiting, &mut ended, &mut may_start);
    }
    ended
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
    }

    /// An arm body that waits `ms` milliseconds `times` times, as a model
    /// or tool call would, and returns `value`.
    fn waits(handle: &tokio::runtime::Handle, ms: u64, times: usize, value: i64) -> ArmBody<i64> {
        let handle = handle.clone();
        ArmBody::new(move || {
            for _ in 0..times {
                wait(&handle, tokio::time::sleep(Duration::from_millis(ms)));
            }
            value
        })
    }

    fn values(ended: Vec<Option<ArmEnded<i64>>>) -> Vec<Option<i64>> {
        ended.into_iter().map(|arm| arm.map(|arm| arm.value)).collect()
    }

    #[test]
    fn arms_wait_at_once_and_end_in_arm_order() {
        // Each arm swaps the process-wide outage slots, so this runs alone.
        let _serial = super::super::outage::tests_serial();
        let rt = runtime();
        let handle = rt.handle().clone();
        // Overlap is counted, not timed (a slow runner can exceed any wall
        // clock bound): each arm counts itself waiting, and all four must
        // be waiting at once. Smaller values wait longer, so the arms
        // finish in reverse.
        let in_flight = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let most = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let bodies = (1..=4)
            .map(|n| {
                let handle = handle.clone();
                let (in_flight, most) = (in_flight.clone(), most.clone());
                ArmBody::new(move || {
                    use std::sync::atomic::Ordering::SeqCst;
                    let now = in_flight.fetch_add(1, SeqCst) + 1;
                    most.fetch_max(now, SeqCst);
                    wait(&handle, tokio::time::sleep(Duration::from_millis(200 - n as u64 * 40)));
                    in_flight.fetch_sub(1, SeqCst);
                    n
                })
            })
            .collect();
        let ended = run_arms(&handle, bodies, 4, |_, _| true);
        assert_eq!(values(ended), [Some(1), Some(2), Some(3), Some(4)]);
        assert_eq!(most.load(std::sync::atomic::Ordering::SeqCst), 4, "the waits did not overlap");
    }

    /// A wait through the bridge's own helper, the one model calls and typed
    /// tools use, suspends its arm like any other, so two arms' calls
    /// overlap.
    #[test]
    fn calls_through_the_bridge_overlap_on_arms() {
        // Each arm swaps the process-wide outage slots, so this runs alone.
        let _serial = super::super::outage::tests_serial();
        let rt = runtime();
        let handle = rt.handle().clone();
        // Overlap is measured, not timed: each call counts itself in flight
        // while it waits, and the most at once must be both. A wall-clock
        // bound failed on an overloaded CI runner that took longer than the
        // calls would one after another, which says nothing about blocking.
        let in_flight = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let most = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let call = |handle: &tokio::runtime::Handle, value: i64| {
            let handle = handle.clone();
            let (in_flight, most) = (in_flight.clone(), most.clone());
            ArmBody::new(move || {
                super::super::outage::within_deadline(&handle, async move {
                    use std::sync::atomic::Ordering::SeqCst;
                    let now = in_flight.fetch_add(1, SeqCst) + 1;
                    most.fetch_max(now, SeqCst);
                    tokio::time::sleep(Duration::from_millis(150)).await;
                    in_flight.fetch_sub(1, SeqCst);
                    Ok::<i64, crate::RuntimeError>(value)
                })
                .expect("the call answers")
            })
        };
        let ended = run_arms(&handle, vec![call(&handle, 1), call(&handle, 2)], 2, |_, _| true);
        assert_eq!(values(ended), [Some(1), Some(2)]);
        assert_eq!(most.load(std::sync::atomic::Ordering::SeqCst), 2, "the bridge's wait blocked the other arm");
    }

    #[test]
    fn no_more_than_the_limit_wait_at_once() {
        // Each arm swaps the process-wide outage slots, so this runs alone.
        let _serial = super::super::outage::tests_serial();
        let rt = runtime();
        let handle = rt.handle().clone();
        let running = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let bodies = (0..6i64)
            .map(|n| {
                let (handle, running, most) = (handle.clone(), running.clone(), most.clone());
                ArmBody::new(move || {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    wait(&handle, tokio::time::sleep(Duration::from_millis(20)));
                    running.fetch_sub(1, Ordering::SeqCst);
                    n
                })
            })
            .collect();
        let ended = run_arms(&handle, bodies, 2, |_, _| true);
        assert_eq!(values(ended), (0..6i64).map(Some).collect::<Vec<_>>());
        assert_eq!(most.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn once_settle_says_stop_no_further_arm_starts() {
        // Each arm swaps the process-wide outage slots, so this runs alone.
        let _serial = super::super::outage::tests_serial();
        let rt = runtime();
        let handle = rt.handle().clone();
        let bodies = (0..4).map(|n| waits(&handle, 5, 1, n)).collect();
        let ended = run_arms(&handle, bodies, 1, |index, _| index != 1);
        assert_eq!(values(ended), [Some(0), Some(1), None, None]);
    }

    #[test]
    fn a_group_nested_in_an_arm_lets_the_arms_outside_run() {
        // Each arm swaps the process-wide outage slots, so this runs alone.
        let _serial = super::super::outage::tests_serial();
        let rt = runtime();
        let handle = rt.handle().clone();
        let nested = |handle: &tokio::runtime::Handle| {
            let handle = handle.clone();
            ArmBody::new(move || {
                let inner = (0..2).map(|n| waits(&handle, 400, 1, n)).collect();
                values(run_arms(&handle, inner, 2, |_, _| true)).into_iter().flatten().sum::<i64>()
            })
        };
        let started = Instant::now();
        let ended = run_arms(&handle, vec![nested(&handle), nested(&handle), waits(&handle, 400, 1, 7)], 3, |_, _| true);
        let took = started.elapsed();
        assert_eq!(values(ended), [Some(1), Some(1), Some(7)]);
        // Every one of the five waits overlaps: about 400 ms, where a
        // nested group blocking the arms outside takes 1200 ms or more. The
        // bound sits halfway, so a loaded machine does not fail it (it
        // once sat at 250 ms between 100 and 300, and CI went past it).
        assert!(took < Duration::from_millis(800), "a nested group blocked the arms outside: {took:?}");
    }

    #[test]
    fn each_arm_has_its_own_deadlines_and_outage() {
        let rt = runtime();
        let handle = rt.handle().clone();
        let _serial = super::super::outage::tests_serial();
        super::super::outage::corvid_outage_catching();
        let fails: ArmBody<i64> = {
            let handle = handle.clone();
            ArmBody::new(move || {
                super::super::outage::corvid_deadline_begin(1_000);
                wait(&handle, tokio::time::sleep(Duration::from_millis(10)));
                super::super::outage::fail(
                    "corvid: the lookup failed".to_string(),
                    Some(super::super::outage::Caught::new(corvid_ast::FailureKind::Tool, "lookup", "the lookup failed")),
                );
                0
            })
        };
        let checks: ArmBody<i64> = {
            let handle = handle.clone();
            ArmBody::new(move || {
                wait(&handle, tokio::time::sleep(Duration::from_millis(30)));
                // The other arm's deadline and outage are not this arm's.
                super::super::outage::corvid_deadline_depth() * 10 + super::super::outage::corvid_outage_pending()
            })
        };
        let ended = run_arms(&handle, vec![fails, checks], 2, |_, _| true);
        let ended: Vec<_> = ended.into_iter().map(Option::unwrap).collect();
        assert_eq!(ended[0].outage(), Some("corvid: the lookup failed"));
        assert_eq!((ended[1].value, ended[1].outage()), (0, None));
        assert_eq!(super::super::outage::corvid_outage_pending(), 0, "an arm's outage stays with the arm");
        assert_eq!(super::super::outage::corvid_deadline_depth(), 0, "an arm's deadline stays with the arm");
    }
}
