use crate::attestation_store::AttestationStore;
use crate::llm::TokenUsage;
use corvid_decimal::Decimal;
use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

pub const NULL_OBSERVATION_HANDLE: u64 = 0;

#[derive(Debug, Clone, PartialEq)]
pub struct Observation {
    pub cost_usd: f64,
    pub latency_ms: u64,
    pub tokens_in: u64,
    pub tokens_out: u64,
    pub exceeded_bound: bool,
}

/// Money in native code is exact (exact money EM-2), as in the
/// interpreter: a spend and its budget are `Decimal`, so a $0.30 budget
/// holds three $0.10 calls. `None` is a spend past what `Decimal` holds,
/// which passes every budget: native code stops rather than let it through.
type Spent = Option<Decimal>;

/// A budget handed in as a number, from compiled code or a C host, read
/// exactly: the shortest decimal that reads back as it, so `$0.30` is 0.30.
/// One that is not a finite number holds to nothing, never to more.
fn exact_bound(bound: f64) -> Decimal {
    Decimal::from_float(bound).unwrap_or(Decimal::ZERO)
}

/// A spend as a number, for the C interface and the trace: a spend past an
/// exact amount is infinite, so a host reading it never sees a small one.
fn spent_number(spent: Spent) -> f64 {
    spent.map_or(f64::INFINITY, |spent| spent.to_float())
}

#[derive(Debug)]
struct ActiveObservation {
    started_at: Instant,
    declared_bound: Option<Decimal>,
    cost: Spent,
    tokens_in: u64,
    tokens_out: u64,
}

impl ActiveObservation {
    fn new(declared_bound: Option<Decimal>) -> Self {
        Self {
            started_at: Instant::now(),
            declared_bound,
            cost: Some(Decimal::ZERO),
            tokens_in: 0,
            tokens_out: 0,
        }
    }

    /// Adds a spend exactly.
    fn charge(&mut self, cost: Spent) {
        self.cost = match (self.cost, cost) {
            (Some(spent), Some(cost)) if cost <= Decimal::ZERO => Some(spent),
            (Some(spent), Some(cost)) => spent.checked_add(&cost).ok(),
            _ => None,
        };
    }

    /// The budget and the spend, when the spend passed it.
    fn passed(&self) -> Option<(f64, f64)> {
        let bound = self.declared_bound?;
        match self.cost {
            Some(spent) if spent <= bound => None,
            spent => Some((bound.to_float(), spent_number(spent))),
        }
    }

    fn finish(self) -> Observation {
        Observation {
            cost_usd: spent_number(self.cost),
            latency_ms: self.started_at.elapsed().as_millis().min(u128::from(u64::MAX)) as u64,
            tokens_in: self.tokens_in,
            tokens_out: self.tokens_out,
            exceeded_bound: self.passed().is_some(),
        }
    }
}

pub struct ObservationScope {
    finished: bool,
}

impl ObservationScope {
    pub fn finish(mut self) -> u64 {
        self.finished = true;
        ACTIVE_OBSERVATIONS.with(|stack| {
            let Some(active) = stack.borrow_mut().pop() else {
                return NULL_OBSERVATION_HANDLE;
            };
            let mut store = store().lock().unwrap();
            store.insert(Arc::new(active.finish()))
        })
    }
}

impl Drop for ObservationScope {
    fn drop(&mut self) {
        if self.finished {
            return;
        }
        ACTIVE_OBSERVATIONS.with(|stack| {
            let _ = stack.borrow_mut().pop();
        });
    }
}

pub fn begin_observation(declared_bound_usd: Option<f64>) -> ObservationScope {
    begin_observation_exact(declared_bound_usd.map(exact_bound))
}

/// [`begin_observation`] with the bound exact, as native code's compiled
/// `@budget` gives it (exact money XM-2).
pub fn begin_observation_exact(declared_bound: Option<Decimal>) -> ObservationScope {
    ACTIVE_OBSERVATIONS.with(|stack| {
        stack
            .borrow_mut()
            .push(ActiveObservation::new(declared_bound));
    });
    ObservationScope { finished: false }
}

/// Records a model call's tokens and exact cost in every observation open.
pub fn record_llm_usage(usage: TokenUsage, cost: Decimal) {
    let passed = ACTIVE_OBSERVATIONS.with(|stack| {
        let mut stack = stack.borrow_mut();
        for active in stack.iter_mut() {
            active.tokens_in += usage.prompt_tokens as u64;
            active.tokens_out += usage.completion_tokens as u64;
            active.charge(Some(cost));
        }
        passed_bound(&stack)
    });
    stop_if_passed(passed);
}

/// Stops the program when a spend passed a budget and native code stops on
/// it. A budget is a limit, not an outage: no `try` takes it, so the
/// program stops here, as the interpreter's run does.
fn stop_if_passed(passed: Option<(f64, f64)>) {
    if let Some((budget, used)) = passed {
        if BUDGET_STOPS.load(std::sync::atomic::Ordering::Relaxed) {
            crate::ffi_bridge::outage::fail_stop_typed(
                format!("corvid: {}", crate::budget::budget_exceeded_message(budget, used)),
                crate::ffi_bridge::outage::LibraryStop::BudgetExceeded,
                Some(crate::public_failure_text::TypedStop::Budget { budget }),
            );
        }
    }
}

/// Whether native code stops the program the moment a spend passes a
/// `@budget` (native parallel arms NP-4a). A native binary's `main`
/// turns it on; a library leaves it off, and its host reads each call's
/// observation (`corvid_observation_exceeded_bound`) instead.
static BUDGET_STOPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Turns on stopping the program when a spend passes a budget.
pub fn stop_when_budget_passed() {
    BUDGET_STOPS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The first budget, outermost first, whose observation's spend passed it,
/// with that spend: the order the interpreter checks enclosing budgets in.
fn passed_bound(stack: &[ActiveObservation]) -> Option<(f64, f64)> {
    stack.iter().find_map(ActiveObservation::passed)
}

/// Whether native code running here is inside a budget: a budget scope, an
/// exported agent's bound, or an arm's view of one (model prices MP-2).
pub fn budget_open() -> bool {
    ACTIVE_OBSERVATIONS.with(|stack| stack.borrow().iter().any(|open| open.declared_bound.is_some()))
}

/// What the running code may still spend, exact: the least that any open
/// budget leaves, never below zero; `None` when no budget is open. An
/// approver reads it as `ApprovalContext.budget_left` (approvers OA-2).
pub fn budget_left() -> Option<Decimal> {
    ACTIVE_OBSERVATIONS.with(|stack| {
        stack
            .borrow()
            .iter()
            .filter_map(|open| {
                let bound = open.declared_bound?;
                let left = open.cost.and_then(|spent| bound.checked_sub(&spent).ok()).unwrap_or(Decimal::ZERO);
                Some(if left < Decimal::ZERO { Decimal::ZERO } else { left })
            })
            .fold(None, |least: Option<Decimal>, left| Some(match least {
                Some(least) if least <= left => least,
                _ => left,
            }))
    })
}

/// Opens the budget scope of a call to an agent with a `@budget` of
/// `bound`: everything the call spends is held to it, as well as to every
/// budget open around it. Closed by [`end_budget_scope`] when the call
/// returns, which it does on every path, an unwinding outage included.
///
/// The bound is read exactly (see [`exact_bound`]).
pub fn begin_budget_scope(bound: f64) {
    begin_budget_scope_exact(exact_bound(bound));
}

/// [`begin_budget_scope`] with the bound exact, as native code's compiled
/// `@budget` gives it (exact money XM-2).
pub fn begin_budget_scope_exact(bound: Decimal) {
    ACTIVE_OBSERVATIONS.with(|stack| stack.borrow_mut().push(ActiveObservation::new(Some(bound))));
}

/// Closes the innermost budget scope. Nothing is stored: a budget scope
/// exists to be checked, not reported.
pub fn end_budget_scope() {
    ACTIVE_OBSERVATIONS.with(|stack| {
        stack.borrow_mut().pop();
    });
}

/// What one parallel arm spent: its model calls' tokens and exact cost.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spend {
    /// `None` is a spend past what `Decimal` holds.
    pub cost: Option<Decimal>,
    pub tokens_in: u64,
    pub tokens_out: u64,
}

impl Spend {
    /// What was spent after `earlier`, a spend this one grew from.
    pub(crate) fn since(&self, earlier: &Spend) -> Spend {
        Spend {
            cost: match (self.cost, earlier.cost) {
                (Some(now), Some(then)) => now.checked_sub(&then).ok(),
                _ => None,
            },
            tokens_in: self.tokens_in.saturating_sub(earlier.tokens_in),
            tokens_out: self.tokens_out.saturating_sub(earlier.tokens_out),
        }
    }
}

impl Default for Spend {
    fn default() -> Self {
        Self { cost: Some(Decimal::ZERO), tokens_in: 0, tokens_out: 0 }
    }
}

impl Spend {
    /// The cost as a number, for the trace: infinite past an exact amount.
    pub fn cost_usd(&self) -> f64 {
        spent_number(self.cost)
    }
}

/// A parallel arm's own observation stacks. Every compiled agent pushes a
/// scope when it starts and pops it when it ends, and arms take turns on
/// one thread, so each arm keeps its own stacks, swapped in while it runs;
/// shared, one arm's agent would pop another's scope. An arm starts with one
/// observation of its own, which gathers everything it spends; its group
/// charges that to the enclosing scopes at the join, in arm order.
pub(crate) struct ArmObservations {
    active: Vec<ActiveObservation>,
    direct: Vec<ObservationScope>,
    /// Where in `active` the observation of the arm's own spend sits.
    own: usize,
}

impl ArmObservations {
    /// An arm's stacks as it starts, inside the code running now: a view of
    /// each budget open here, at what has been spent under it so far, so the
    /// arm is held to every budget around it as it spends, as on the
    /// interpreter; then the observation of the arm's own spend. The views
    /// are checked, never reported: the arm's own spend reaches the scopes
    /// themselves at the join.
    pub(crate) fn within_running() -> Self {
        let mut active: Vec<ActiveObservation> = ACTIVE_OBSERVATIONS.with(|stack| {
            stack
                .borrow()
                .iter()
                .filter(|open| open.declared_bound.is_some())
                .map(|open| ActiveObservation {
                    declared_bound: open.declared_bound,
                    cost: open.cost,
                    ..ActiveObservation::new(None)
                })
                .collect()
        });
        let own = active.len();
        active.push(ActiveObservation::new(None));
        Self { active, direct: Vec::new(), own }
    }

    /// Everything the arm spent so far.
    pub(crate) fn spend(&self) -> Spend {
        self.active.get(self.own).map_or_else(Spend::default, |arm| Spend {
            cost: arm.cost,
            tokens_in: arm.tokens_in,
            tokens_out: arm.tokens_out,
        })
    }
}

/// Exchanges `observations` with the running code's own, in place: called
/// once to put an arm's stacks in place and again to put them back.
pub(crate) fn exchange_arm_observations(observations: &mut ArmObservations) {
    ACTIVE_OBSERVATIONS.with(|stack| std::mem::swap(&mut *stack.borrow_mut(), &mut observations.active));
    DIRECT_OBSERVATION_SCOPES.with(|stack| std::mem::swap(&mut *stack.borrow_mut(), &mut observations.direct));
}

/// Charges what an arm spent to every observation open in the running
/// code, as if the arm's model calls had been made here.
pub(crate) fn charge_spend(spend: Spend) {
    let passed = ACTIVE_OBSERVATIONS.with(|stack| {
        let mut stack = stack.borrow_mut();
        for active in stack.iter_mut() {
            active.tokens_in += spend.tokens_in;
            active.tokens_out += spend.tokens_out;
            active.charge(spend.cost);
        }
        passed_bound(&stack)
    });
    // Arms that each kept within a budget can pass it together.
    stop_if_passed(passed);
}

pub fn cost_usd_for_handle(handle: u64) -> Option<f64> {
    if handle == NULL_OBSERVATION_HANDLE {
        return None;
    }
    let store = store().lock().unwrap();
    store.get(handle).map(|observation| observation.cost_usd)
}

pub fn latency_ms_for_handle(handle: u64) -> Option<u64> {
    if handle == NULL_OBSERVATION_HANDLE {
        return None;
    }
    let store = store().lock().unwrap();
    store.get(handle).map(|observation| observation.latency_ms)
}

pub fn tokens_in_for_handle(handle: u64) -> Option<u64> {
    if handle == NULL_OBSERVATION_HANDLE {
        return None;
    }
    let store = store().lock().unwrap();
    store.get(handle).map(|observation| observation.tokens_in)
}

pub fn tokens_out_for_handle(handle: u64) -> Option<u64> {
    if handle == NULL_OBSERVATION_HANDLE {
        return None;
    }
    let store = store().lock().unwrap();
    store.get(handle).map(|observation| observation.tokens_out)
}

pub fn exceeded_bound_for_handle(handle: u64) -> Option<bool> {
    if handle == NULL_OBSERVATION_HANDLE {
        return None;
    }
    let store = store().lock().unwrap();
    store.get(handle).map(|observation| observation.exceeded_bound)
}

pub fn release_handle(handle: u64) -> bool {
    if handle == NULL_OBSERVATION_HANDLE {
        return true;
    }
    let mut store = store().lock().unwrap();
    store.remove(handle)
}

pub fn emit_debug_leak_warning() {
    let store = store().lock().unwrap();
    store.emit_debug_leak_warning();
}

thread_local! {
    static ACTIVE_OBSERVATIONS: RefCell<Vec<ActiveObservation>> = const { RefCell::new(Vec::new()) };
    static DIRECT_OBSERVATION_SCOPES: RefCell<Vec<ObservationScope>> = const { RefCell::new(Vec::new()) };
}

static STORE: OnceLock<Mutex<AttestationStore<Observation>>> = OnceLock::new();

fn store() -> &'static Mutex<AttestationStore<Observation>> {
    STORE.get_or_init(|| Mutex::new(AttestationStore::new("observation handle store")))
}

pub fn begin_direct_observation(declared_bound_usd: Option<f64>) {
    begin_direct_observation_exact(declared_bound_usd.map(exact_bound));
}

/// [`begin_direct_observation`] with the bound exact (exact money XM-2).
pub fn begin_direct_observation_exact(declared_bound: Option<Decimal>) {
    DIRECT_OBSERVATION_SCOPES.with(|scopes| {
        scopes
            .borrow_mut()
            .push(begin_observation_exact(declared_bound));
    });
}

pub fn finish_direct_observation() -> u64 {
    DIRECT_OBSERVATION_SCOPES.with(|scopes| {
        scopes
            .borrow_mut()
            .pop()
            .map(ObservationScope::finish)
            .unwrap_or(NULL_OBSERVATION_HANDLE)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usd(text: &str) -> Decimal {
        Decimal::parse(text).unwrap()
    }

    /// The budget left is the least any open budget leaves, exact, never
    /// below zero, and `None` with no budget open.
    #[test]
    fn budget_left_is_the_tightest_open_budget() {
        assert_eq!(budget_left(), None);
        let usage = TokenUsage { prompt_tokens: 1, completion_tokens: 1, total_tokens: 2, cache_read_tokens: 0, cache_write_tokens: 0 };
        begin_budget_scope_exact(usd("1.00"));
        begin_budget_scope_exact(usd("0.30"));
        record_llm_usage(usage.clone(), usd("0.10"));
        assert_eq!(budget_left(), Some(usd("0.20")), "0.30 - 0.10 is tighter than 1.00 - 0.10");
        record_llm_usage(usage, usd("0.25"));
        assert_eq!(budget_left(), Some(usd("0")), "spent past the inner budget: nothing left");
        end_budget_scope();
        assert_eq!(budget_left(), Some(usd("0.65")));
        end_budget_scope();
        assert_eq!(budget_left(), None);
    }

    #[test]
    fn release_zero_is_noop() {
        assert!(release_handle(NULL_OBSERVATION_HANDLE));
    }

    #[test]
    fn observation_roundtrips_all_fields() {
        let scope = begin_observation(Some(0.5));
        record_llm_usage(
            TokenUsage {
                prompt_tokens: 11,
                completion_tokens: 7,
                total_tokens: 18,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
            },
            usd("0.25"),
        );
        let handle = scope.finish();
        assert_ne!(handle, NULL_OBSERVATION_HANDLE);
        assert_eq!(tokens_in_for_handle(handle), Some(11));
        assert_eq!(tokens_out_for_handle(handle), Some(7));
        assert_eq!(exceeded_bound_for_handle(handle), Some(false));
        assert_eq!(cost_usd_for_handle(handle), Some(0.25));
        assert!(latency_ms_for_handle(handle).unwrap() <= 1_000);
        assert!(release_handle(handle));
    }

    #[test]
    fn exceeded_bound_tracks_declared_budget() {
        let scope = begin_observation(Some(0.1));
        record_llm_usage(TokenUsage::default(), usd("0.25"));
        let handle = scope.finish();
        assert_eq!(exceeded_bound_for_handle(handle), Some(true));
        assert!(release_handle(handle));
    }

    /// A compiled program's budget holds to the cent (exact money EM-2):
    /// three $0.10 calls fit a $0.30 budget. Added as floats they are
    /// 0.30000000000000004, and native code used to stop the third call.
    #[test]
    fn a_budget_holds_exactly_to_the_cent() {
        let scope = begin_observation(Some(0.3));
        for _ in 0..3 {
            record_llm_usage(TokenUsage::default(), usd("0.1"));
        }
        let handle = scope.finish();
        assert_eq!(exceeded_bound_for_handle(handle), Some(false));
        assert_eq!(cost_usd_for_handle(handle), Some(0.3));
        assert!(release_handle(handle));
        assert_ne!(0.1_f64 + 0.1 + 0.1, 0.3, "the float sum this replaces passes the budget");
    }

    /// A spend past what `Decimal` holds passes every budget, never wraps.
    #[test]
    fn a_spend_past_an_exact_amount_passes_the_budget() {
        let scope = begin_observation(Some(1.0));
        // The largest amount `Decimal` holds: twice it is past it.
        let huge = Decimal::from_parts(10_i128.pow(38) - 1, 0).unwrap();
        record_llm_usage(TokenUsage::default(), huge);
        record_llm_usage(TokenUsage::default(), huge);
        let handle = scope.finish();
        assert_eq!(exceeded_bound_for_handle(handle), Some(true));
        assert_eq!(cost_usd_for_handle(handle), Some(f64::INFINITY));
        assert!(release_handle(handle));
    }

    #[test]
    fn stale_handle_fails_after_release() {
        let handle = begin_observation(None).finish();
        assert!(release_handle(handle));
        assert!(!release_handle(handle));
    }
}
