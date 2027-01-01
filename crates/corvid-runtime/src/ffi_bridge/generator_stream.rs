//! A streaming agent's stream in native code (native streamed prompts
//! NS-6b; see `docs/proposals/native-streamed-prompts.md`, "`yield` in
//! native code").
//!
//! A streaming agent's body runs as a coroutine its reader resumes, on the
//! one native thread, with the machinery `parallel:` arms use
//! (`arm_scheduler::Arm`): a stack of its own, and its own deadlines, held
//! outage, observation stacks and agent frames swapped in while it runs.
//! Each time the reader asks for an item, the body runs until it
//!
//! - yields one (`corvid_stream_yield` puts it in the stream's slot and
//!   suspends the body), which the reader is answered with;
//! - waits, for a model or tool call: the reader waits for it through
//!   `arm_scheduler::wait`, so a reader on an arm lets the other arms run,
//!   and resumes the body with the answer;
//! - returns: the stream has ended, or, when the body returned unwinding a
//!   held outage, failed, and the outage is raised where the reader asked.
//!
//! The body is never dropped while suspended, because its compiled frames
//! hold live values and have no unwind tables. A stream let go before its
//! end resumes the body once more with a cancellation, which
//! `corvid_stream_yield` holds; the body's outage test after it unwinds by
//! ordinary returns, releasing what is live.
//!
//! Pulled, as a prompt's stream is: no item is computed before the reader
//! asks for it. What the body spends is charged to the budgets open where
//! its stream is read after each time it runs (NS-6b-3), and the agent's own
//! `@budget` scope, opened by its compiled entry, holds it as it spends.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use corosensei::CoroutineResult;

use super::arm_scheduler::{suspend_for_item, wait, Answer, Arm, ArmBody};

/// What a let-go stream resumes its body with.
struct Cancel;

thread_local! {
    /// The item slot of the generator whose body runs now on this thread.
    static CURRENT_ITEM: RefCell<Option<Rc<Cell<Option<i64>>>>> = const { RefCell::new(None) };
}

/// How the body went, the time the reader resumed it.
pub(crate) enum Step {
    /// An item, owned by the reader now.
    Item(i64),
    /// The body returned.
    Ended,
    /// The body returned unwinding an outage, now raised in the reader.
    Failed,
}

/// A streaming agent's body, run as its reader asks for items.
pub(crate) struct GeneratorStream {
    /// The body, until it returns.
    body: Option<Arm<()>>,
    /// Where the body puts the item it yields.
    item: Rc<Cell<Option<i64>>>,
    /// Whether an item is a counted heap value, released if the body hands
    /// one out while it unwinds from a cancellation.
    counted: bool,
    /// What the body had spent when it was last charged to its reader.
    charged: crate::observation_handles::Spend,
    handle: tokio::runtime::Handle,
    /// Whether the stream is being let go: its body unwinds from its own
    /// cancellation, which is never raised in its reader.
    letting_go: bool,
}

impl GeneratorStream {
    /// A stream whose items `body` yields, the body not started yet. The
    /// body runs inside the gate of the code that opened the stream: a run
    /// its person cancels, or an arm its group cancels, stops the stream's
    /// next call as it stops its own, as on the interpreter.
    pub(crate) fn new(handle: tokio::runtime::Handle, counted: bool, body: impl FnOnce() + 'static) -> Self {
        let body = match super::arm_scheduler::current_gate() {
            Some(gate) => ArmBody::new(body).with_gate(gate),
            None => ArmBody::new(body),
        };
        Self { body: Some(Arm::new(body)), item: Rc::new(Cell::new(None)), counted, charged: Default::default(), handle, letting_go: false }
    }

    /// Runs the body from where it is suspended, with `input`, until it
    /// yields an item or returns, waiting for each call it makes.
    fn drive(&mut self, mut input: Answer) -> Step {
        // The body runs inside the runtime's context, so a timer or
        // connection it builds before it waits finds the runtime, as an
        // arm's does. Entered only by an outermost reader: inside an arm the
        // context is already entered, and a guard here would outlive the
        // reader's own suspension.
        let _in_runtime = tokio::runtime::Handle::try_current().is_err().then(|| self.handle.enter());
        loop {
            let Some(body) = self.body.as_mut() else { return Step::Ended };
            let outer = CURRENT_ITEM.with(|current| current.replace(Some(self.item.clone())));
            let step = body.resume(input);
            CURRENT_ITEM.with(|current| current.replace(outer));
            // What the body spent this time is charged where its stream is
            // read, as it happens (NS-6b-3): the budgets open there see it
            // at the item that spent it.
            let now = body.spend_so_far();
            let spent = now.since(&self.charged);
            self.charged = now;
            crate::observation_handles::charge_spend(spent);
            match step {
                CoroutineResult::Yield(call) => {
                    if let Some(item) = self.item.take() {
                        return Step::Item(item);
                    }
                    let call = body.polled_as_arm(call);
                    input = wait(&self.handle, call);
                }
                CoroutineResult::Return(()) => {
                    let mut ended = self.body.take().expect("a body that returned exists");
                    // A body its gate stopped at a call (its run's person
                    // cancelled, or its arm's group did) stops its reader
                    // there too, as the call would have outside the stream:
                    // the stream did not complete.
                    if let Some(stopped) = ended.stopped().filter(|_| !self.letting_go) {
                        super::arm_scheduler::stop_call(stopped);
                        return Step::Failed;
                    }
                    // Its spend was charged as it resumed.
                    let (failure, _) = ended.ended();
                    return match failure {
                        Some(outage) => {
                            super::outage::raise_outage(outage);
                            Step::Failed
                        }
                        None => Step::Ended,
                    };
                }
            }
        }
    }

    /// The next item, for the reader's `next`.
    pub(crate) fn next(&mut self) -> Step {
        self.drive(Box::new(()))
    }
}

impl Drop for GeneratorStream {
    fn drop(&mut self) {
        if self.body.is_none() {
            return;
        }
        // Let go before its end: the body unwinds from the cancellation, by
        // ordinary returns, and the cancellation is the body's own, never
        // raised in its reader.
        let outer = super::outage::swap_arm_slots(super::outage::ArmSlots::inherited());
        self.letting_go = true;
        let mut input: Answer = Box::new(Cancel);
        loop {
            match self.drive(input) {
                Step::Item(item) => {
                    if self.counted && item != 0 {
                        // SAFETY: the stream's items are counted heap values,
                        // and the body handed this one over, so the stream owns it.
                        unsafe { super::prompt_stream_object::release_item(item) };
                    }
                    input = Box::new(Cancel);
                }
                Step::Ended | Step::Failed => break,
            }
        }
        super::outage::swap_arm_slots(outer);
    }
}

/// Hands `item` to the reader of the streaming agent whose body runs now,
/// and suspends the body until the reader asks for the next one. Returns 0.
/// When the stream is let go instead, a cancellation is held, and the
/// body's outage test unwinds it.
///
/// # Safety
/// `item` must be a value the body owns, which passes to the reader.
#[no_mangle]
pub unsafe extern "C" fn corvid_stream_yield(item: i64) -> i64 {
    let Some(slot) = CURRENT_ITEM.with(|current| current.borrow().clone()) else {
        super::outage::fail("corvid: internal compiler error: `yield` outside a streaming agent's body".to_string(), None);
        return 0;
    };
    slot.set(Some(item));
    match suspend_for_item() {
        Some(answer) if answer.is::<Cancel>() => {
            super::outage::hold_cancellation("corvid: the stream's reader let it go".to_string());
        }
        Some(_) => {}
        None => super::outage::fail("corvid: internal compiler error: a streaming agent's body ran off its coroutine".to_string(), None),
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap()
    }

    /// A body that yields `count` numbers, waiting before each as a model
    /// call would, and records how far it got.
    fn counting(handle: &tokio::runtime::Handle, count: i64, reached: Rc<Cell<i64>>) -> impl FnOnce() + 'static {
        let handle = handle.clone();
        move || {
            for n in 1..=count {
                wait(&handle, tokio::time::sleep(Duration::from_millis(5)));
                reached.set(n);
                // SAFETY: a plain number, in a stream whose items are not counted.
                unsafe { corvid_stream_yield(n) };
                if super::super::outage::cancellation_held() {
                    return;
                }
            }
        }
    }

    #[test]
    fn items_are_read_in_order_as_asked_for() {
        let _serial = super::super::outage::tests_serial();
        let rt = runtime();
        let reached = Rc::new(Cell::new(0));
        let mut stream = GeneratorStream::new(rt.handle().clone(), false, counting(rt.handle(), 3, reached.clone()));
        assert_eq!(reached.get(), 0, "nothing runs before the reader asks");
        let mut read = Vec::new();
        loop {
            match stream.next() {
                Step::Item(n) => {
                    read.push(n);
                    assert_eq!(reached.get(), n, "pulled: the body is one item ahead of nothing");
                }
                Step::Ended => break,
                Step::Failed => panic!("the body does not fail"),
            }
        }
        assert_eq!(read, [1, 2, 3]);
    }

    #[test]
    fn a_stream_let_go_unwinds_its_body() {
        let _serial = super::super::outage::tests_serial();
        let rt = runtime();
        let reached = Rc::new(Cell::new(0));
        let finished = Rc::new(Cell::new(false));
        let body = {
            let (inner, finished) = (counting(rt.handle(), 10, reached.clone()), finished.clone());
            move || {
                inner();
                finished.set(true);
            }
        };
        let mut stream = GeneratorStream::new(rt.handle().clone(), false, body);
        assert!(matches!(stream.next(), Step::Item(1)));
        drop(stream);
        assert_eq!(reached.get(), 1, "the body computed nothing past the item it was suspended at");
        assert!(finished.get(), "the body returned, by its own ordinary return");
        assert!(!super::super::outage::cancellation_held(), "the cancellation stayed the body's");
    }

    #[test]
    fn a_body_that_fails_fails_its_reader() {
        let _serial = super::super::outage::tests_serial();
        let rt = runtime();
        super::super::outage::corvid_outage_catching();
        let mut stream = GeneratorStream::new(rt.handle().clone(), false, move || {
            // SAFETY: a plain number, in a stream whose items are not counted.
            unsafe { corvid_stream_yield(7) };
            let caught = super::super::outage::Caught::new(corvid_ast::FailureKind::Tool, "lookup", "the second item could not be made");
            super::super::outage::fail("corvid: the second item could not be made".to_string(), Some(caught));
        });
        assert!(matches!(stream.next(), Step::Item(7)));
        assert!(matches!(stream.next(), Step::Failed));
        // The body's outage is the reader's now, for a `try` around it.
        let reader = super::super::outage::swap_arm_slots(super::super::outage::ArmSlots::inherited());
        assert!(!reader.cancelled(), "a failure, not a cancellation, is held");
        assert!(matches!(stream.next(), Step::Ended), "a failed stream yields nothing more");
    }

    /// A reader on a `parallel:` arm waits for its generator's calls
    /// through the arm scheduler, so the other arms run meanwhile. Overlap
    /// is counted, not timed.
    #[test]
    fn a_reader_on_an_arm_lets_the_other_arms_run_while_its_body_waits() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        use std::sync::Arc;
        let _serial = super::super::outage::tests_serial();
        let rt = runtime();
        let handle = rt.handle().clone();
        let in_flight = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let waiting = |handle: &tokio::runtime::Handle, in_flight: &Arc<AtomicUsize>, most: &Arc<AtomicUsize>| {
            let (handle, in_flight, most) = (handle.clone(), in_flight.clone(), most.clone());
            move || {
                let now = in_flight.fetch_add(1, SeqCst) + 1;
                most.fetch_max(now, SeqCst);
                wait(&handle, tokio::time::sleep(Duration::from_millis(60)));
                in_flight.fetch_sub(1, SeqCst);
            }
        };
        let reader = {
            let (handle, body_wait) = (handle.clone(), waiting(&handle, &in_flight, &most));
            super::super::arm_scheduler::ArmBody::new(move || {
                let mut stream = GeneratorStream::new(handle, false, move || {
                    body_wait();
                    // SAFETY: a plain number, in a stream whose items are not counted.
                    unsafe { corvid_stream_yield(1) };
                });
                let mut sum = 0;
                while let Step::Item(n) = stream.next() {
                    sum += n;
                }
                sum
            })
        };
        let other = {
            let other_wait = waiting(&handle, &in_flight, &most);
            super::super::arm_scheduler::ArmBody::new(move || {
                other_wait();
                10
            })
        };
        let ended = super::super::arm_scheduler::run_arms(&handle, vec![reader, other], 2, |_, _| true);
        let values: Vec<i64> = ended.into_iter().map(|arm| arm.expect("both ran").value).collect();
        assert_eq!(values, [1, 10]);
        assert_eq!(most.load(SeqCst), 2, "the generator's wait blocked the other arm");
    }
}
