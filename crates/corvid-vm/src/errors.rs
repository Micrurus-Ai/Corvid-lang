//! Runtime errors raised by the interpreter.
//!
//! These are distinct from the compile-time errors in `corvid-types`. A
//! program that passes the type checker can still raise these at runtime
//! (division by zero, unapproved action at a bypassed boundary, etc.).

use corvid_ast::Span;
use corvid_resolve::LocalId;
use corvid_runtime::RuntimeError;
use std::fmt;

#[derive(Debug, Clone)]
pub struct InterpError {
    pub kind: InterpErrorKind,
    pub span: Span,
    /// The agent whose body the error arose in, by its id, set at the
    /// first agent boundary it crosses. With the program's IR it names the
    /// file `span` is in: an agent from an imported module has that
    /// module's spans (`IrFile::agent_module`). An id and not a name: two
    /// agents in two files may share a name.
    pub agent: Option<corvid_resolve::DefId>,
    /// The tool, connector, prompt or model call an outage came out of,
    /// by its declared name, set where the call returns it. A
    /// `try ... else failure -> ...` fallback reads it as `failure.call`.
    pub call: Option<String>,
    /// What a `try ... else` fallback says on standard error when it
    /// answers in place of this failure, for a failure the program's
    /// author can correct: a recorded answer its prompt's type refused.
    /// Native code carries the same sentence with its caught failure.
    pub said_by_fallback: Option<String>,
}

impl InterpError {
    pub fn new(kind: InterpErrorKind, span: Span) -> Self {
        Self { kind, span, agent: None, call: None, said_by_fallback: None }
    }

    /// Whether this failure is the outside world's (see
    /// [`InterpErrorKind::is_outage`]).
    pub fn is_outage(&self) -> bool {
        self.kind.is_outage()
    }

    /// This failure as its run's record says it: where in the source it
    /// arose, then what happened. A request that ran out of time arose
    /// nowhere in the source, so its record is the sentence its caller was
    /// answered with.
    pub fn as_recorded(&self) -> String {
        match self.kind {
            InterpErrorKind::RequestTimeLimit { .. } => self.kind.to_string(),
            _ => self.to_string(),
        }
    }

    /// The call this failure came out of: the one the interpreter saw
    /// return it, else the one the runtime's error names itself.
    pub fn failed_call(&self) -> Option<String> {
        self.call.clone().or_else(|| match &self.kind {
            InterpErrorKind::Runtime(error) => error.failed_call(),
            _ => None,
        })
    }
}

impl InterpErrorKind {
    /// The one rule `try ... retry` and `try ... else` use: a timeout,
    /// an unusable reply, or a runtime outage (a tool, model, database
    /// or provider that failed). A bug (arithmetic, an index, a
    /// refinement, a type mismatch) and a decision or a limit (a denied
    /// approval, a budget, a confidence floor, a token ceiling) are never
    /// outages.
    pub fn is_outage(&self) -> bool {
        self.outage_kind().is_some()
    }

    /// Whether a row `show_each` draws may be marked for this stop and the
    /// rest of the list drawn (docs/proposals/one-row-that-cannot-be-shown.md):
    /// a fault in the row's own computation. A limit, a person's stop, an
    /// outage, a decision, or a construct this engine does not run is not
    /// the row's, and still stops the page. Every kind is named, so a new
    /// one is decided here.
    pub fn is_the_rows_own_fault(&self) -> bool {
        match self {
            Self::TypeMismatch { .. }
            | Self::UnknownField { .. }
            | Self::Arithmetic(_)
            | Self::FloatArithmetic(_)
            | Self::IndexOutOfBounds { .. }
            | Self::MissingMapKey { .. }
            | Self::RefinementViolated { .. }
            | Self::RuleRefused { .. }
            | Self::ArgumentOutOfRange { .. }
            | Self::MissingReturn
            | Self::Other(_) => true,
            Self::Timeout { .. }
            | Self::RequestTimeLimit { .. }
            | Self::StepLimit
            | Self::CallsNestTooDeep { .. }
            | Self::UndefinedLocal(_)
            | Self::BudgetExceeded { .. }
            | Self::FanOutOverBudget { .. }
            | Self::FanOutLimit { .. }
            | Self::ParallelArmCancelled
            | Self::StoppedByPerson
            | Self::ConfidenceFloorBreached { .. }
            | Self::TokenLimitExceeded { .. }
            | Self::NotImplemented(_)
            | Self::ApprovalDenied(_)
            | Self::CallerLacksAuthority { .. }
            | Self::RefusedForTestCaller { .. }
            | Self::DispatchFailed(_)
            | Self::Runtime(_)
            | Self::Marshal(_)
            | Self::UnusableReply(_) => false,
        }
    }

    /// Whether this is a stop, not a failure: an arm a sibling's failure
    /// cancelled, or a run, or a branch of it, its person stopped. A group
    /// counts such an arm cancelled, and never takes it as its result.
    pub fn is_stop(&self) -> bool {
        matches!(self, Self::ParallelArmCancelled | Self::StoppedByPerson)
    }

    /// The stop for `cause`, in its own words.
    pub fn stopped(cause: corvid_runtime::parallel_group::StopCause) -> Self {
        match cause {
            corvid_runtime::parallel_group::StopCause::SiblingFailed => Self::ParallelArmCancelled,
            corvid_runtime::parallel_group::StopCause::PersonStopped => Self::StoppedByPerson,
        }
    }

    /// What kind of outage this is, or `None` when it is not one.
    pub fn outage_kind(&self) -> Option<corvid_ast::FailureKind> {
        use corvid_ast::FailureKind;
        match self {
            Self::Timeout { .. } => Some(FailureKind::Timeout),
            Self::UnusableReply(_) => Some(FailureKind::Unusable),
            Self::Runtime(error) => error.outage_kind(),
            // A request's own limit is a stop, not a call that failed: no
            // `try` may take it.
            Self::RequestTimeLimit { .. }
            // A spent step budget is never an outage: `try` must not catch it.
            | Self::StepLimit
            | Self::CallsNestTooDeep { .. }
            | Self::UndefinedLocal(_)
            | Self::TypeMismatch { .. }
            | Self::UnknownField { .. }
            | Self::Arithmetic(_)
            | Self::FloatArithmetic(_)
            | Self::IndexOutOfBounds { .. }
            | Self::MissingMapKey { .. }
            | Self::RefinementViolated { .. }
            | Self::RuleRefused { .. }
            | Self::ArgumentOutOfRange { .. }
            | Self::BudgetExceeded { .. }
            | Self::FanOutOverBudget { .. }
            | Self::FanOutLimit { .. }
            | Self::ParallelArmCancelled
            | Self::StoppedByPerson
            | Self::ConfidenceFloorBreached { .. }
            | Self::TokenLimitExceeded { .. }
            | Self::NotImplemented(_)
            | Self::MissingReturn
            | Self::ApprovalDenied(_)
            | Self::CallerLacksAuthority { .. }
            | Self::RefusedForTestCaller { .. }
            | Self::DispatchFailed(_)
            | Self::Marshal(_)
            | Self::Other(_) => None,
        }
    }
}

/// Why a test's direct call to an action was refused for its caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TestCallerRefusal {
    /// Nobody is signed in, and the action needs a signed-in person.
    SignedOut,
    /// `who`, by display name, lacks `missing` (``permission `board.edit` ``).
    Lacks { who: String, missing: String },
}

#[derive(Debug, Clone)]
pub enum InterpErrorKind {
    Timeout { milliseconds: u64 },
    /// The request this run answers is past the `timeout:` its server,
    /// route or action declares, so the run was ended between two steps.
    /// Nothing in the program sees it: never an outage, so no `try` takes
    /// it (`interp/out_of_time.rs`).
    RequestTimeLimit { seconds: u64 },
    /// An evaluation given a step budget used all of it. Only the
    /// compiler sets one, to evaluate a constant expression; it reads this
    /// as "not known while compiling", never as a failure of the program.
    StepLimit,
    /// A program's calls nested deeper than `limit`, counted, which is what
    /// a recursion that never reaches its base case does. It stops the
    /// same call on every machine, before it uses the machine's memory.
    CallsNestTooDeep { limit: u32 },
    /// A local was referenced that has no binding in the current env.
    /// Reaching this typically means the resolver / IR lowering are out
    /// of sync with the interpreter.
    UndefinedLocal(LocalId),

    /// An operation received a value whose type it can't handle.
    /// `got` is the dynamic type name; `expected` is a short description.
    TypeMismatch { expected: String, got: String },

    /// Field access targeted a struct, but the field doesn't exist on it.
    UnknownField { struct_name: String, field: String },

    /// Arithmetic failure (overflow, division by zero, etc.).
    Arithmetic(String),

    /// A `Float` operation with no finite answer: division or modulo by
    /// zero, an answer past the largest `Float`, or `pow` with no real or
    /// finite answer. Told as `Arithmetic` is; kept apart because these
    /// stops are new in 0.2.7, so the compiler warns of a constant one
    /// (`W0215`) where an older arithmetic fault is an error (`E0269`).
    FloatArithmetic(String),

    /// Indexing a list with an out-of-range index.
    IndexOutOfBounds { len: usize, index: i64 },

    /// Changing a map's value in place, or assigning through it, under a
    /// key the map does not hold. `key` is the key as the program shows it.
    MissingMapKey { key: String },

    /// A value built or assigned in code breaks its field's refinement
    /// (B09): `Search(q, n)` with `n` outside `between(1, 50)`.
    /// `rule` is the field's rule, and `measured` what it measures on the
    /// value, which decide what a person is told (`Refinement::told`).
    RefinementViolated { type_name: String, field: String, rule: corvid_ast::Refinement, measured: corvid_ast::Measured, value: String },
    /// A value its field's calc rule refuses (calc refinements): a bug in
    /// what built the value, never an outage. `message` is the rule's
    /// `else "..."`, what a person is told.
    RuleRefused { slot: String, rule: String, message: Option<String>, value: String },
    /// An argument outside its parameter's refinement, found when the
    /// call starts: a bug in the caller, never an outage.
    /// `rule` and `measured` as for `RefinementViolated`.
    ArgumentOutOfRange { callable: String, param: String, rule: corvid_ast::Refinement, measured: corvid_ast::Measured, value: String },

    /// A streaming computation crossed the active cost budget.
    BudgetExceeded { budget: f64, used: f64 },

    /// A fan-out whose items, at their worst case, would cost more than is
    /// left of the budget (B46). It is refused before any item starts, so
    /// it never stops halfway for want of money.
    FanOutOverBudget { items: usize, per_item: f64, remaining: f64 },

    /// A fan-out's `at most` limit, read from a name, is outside 1 to 256.
    FanOutLimit { limit: i64 },

    /// A `parallel` arm was cooperatively cancelled after a sibling
    /// arm failed fast (slice 52d-2). This is a scheduler sentinel, not
    /// a program error: the arm stopped at a tool-dispatch boundary
    /// because it had NOT crossed a non-reversible effect boundary (the
    /// cancellation×reversibility rule). It never escapes the
    /// `parallel` block — the block reports the sibling's real error.
    ParallelArmCancelled,

    /// The person who started the run cancelled it (cancel a run CR-1),
    /// so it stopped before its next model or tool call, or a branch of it
    /// did, or a branch never started. Nothing failed: never an outage, so
    /// no `try` takes it, and it is never told as a sibling's failure.
    StoppedByPerson,

    /// A streaming prompt fell below its declared confidence floor.
    ConfidenceFloorBreached { floor: f64, actual: f64 },

    /// A streaming prompt exceeded its token ceiling.
    TokenLimitExceeded { limit: u64, used: u64 },

    /// The interpreter encountered a construct it doesn't implement yet.
    /// Expected only during staged rollout — should never fire in shipped code.
    NotImplemented(String),

    /// An agent or tool returned without producing a value, but a value was expected.
    MissingReturn,

    /// An approval action was denied or failed at runtime.
    ApprovalDenied(String),

    /// Code called an action, passing a caller (`Caller`) that lacks what
    /// the action's `requires` names. A decision, never an outage.
    CallerLacksAuthority { action: String, caller: String, missing: String },

    /// A test called `action` as the person its `caller:` line names, or as
    /// nobody signed in, and the action's `requires` refused them before
    /// the action ran, as a server would. A decision, never an outage.
    RefusedForTestCaller { action: String, refusal: TestCallerRefusal },

    /// A tool or prompt couldn't be dispatched.
    DispatchFailed(String),

    /// An error bubbled up from `corvid-runtime` (tool/LLM/approval/IO).
    Runtime(RuntimeError),

    /// Marshalling between `Value` and `serde_json::Value` failed at the
    /// runtime boundary: the program's own value could not be sent, or a
    /// developer's override did not fit. A bug, never an outage.
    Marshal(String),

    /// A model's reply, a tool's result or a provider's response did not
    /// fit the declared type, or a judged guard found the reply below its
    /// floor. The outside world answered unusably: an outage, which
    /// `try` can retry or catch, and which a prompt's `with repair`
    /// answers by asking again.
    UnusableReply(String),

    /// Catch-all with message. Prefer adding a dedicated variant over this.
    Other(String),
}

impl fmt::Display for InterpErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UndefinedLocal(id) => write!(f, "local binding #{} is unbound", id.0),
            Self::TypeMismatch { expected, got } => {
                write!(f, "type mismatch: expected `{expected}`, got `{got}`")
            }
            Self::UnknownField { struct_name, field } => {
                write!(f, "no field `{field}` on type `{struct_name}`")
            }
            Self::Arithmetic(msg) | Self::FloatArithmetic(msg) => f.write_str(&corvid_runtime::arithmetic_error::reason(msg)),
            Self::MissingMapKey { key } => f.write_str(&corvid_runtime::missing_map_key::sentence(key)),
            Self::IndexOutOfBounds { len, index } => {
                write!(f, "index {index} out of bounds for list of length {len}")
            }
            Self::RuleRefused { slot, rule, message, value } => {
                let (before, after) = corvid_ast::calc_rule_refusal(slot, rule, message.as_deref());
                write!(f, "{before}{value}{after}")
            }
            // The sentences native code stops with too, from one copy.
            Self::RefinementViolated { type_name, field, rule, measured, value } => {
                let (before, after) = corvid_ast::rule_refusal(&format!("{type_name}.{field}"), rule, *measured);
                write!(f, "{before}{value}{after}")
            }
            Self::ArgumentOutOfRange { callable, param, rule, measured, value } => {
                let (before, after) = corvid_ast::argument_refusal(param, rule, *measured, callable);
                write!(f, "{before}{value}{after}")
            }
            Self::BudgetExceeded { budget, used } => {
                // One message for every budget, on every tier.
                f.write_str(&corvid_runtime::budget::budget_exceeded_message(*budget, *used))
            }
            Self::ParallelArmCancelled => {
                write!(f, "parallel arm cancelled after a sibling failed (reversible boundary)")
            }
            // The one sentence for a person's stop, as their record says it.
            Self::StoppedByPerson => f.write_str(corvid_runtime::activity::PERSON_STOPPED),
            // One wording for a fan-out that does not start, on every tier.
            Self::FanOutOverBudget { items, per_item, remaining } => {
                f.write_str(&corvid_runtime::parallel_group::fan_out_over_budget_message(*items, *per_item, *remaining))
            }
            Self::FanOutLimit { limit } => f.write_str(&corvid_runtime::parallel_group::fan_out_limit_message(*limit)),
            Self::ConfidenceFloorBreached { floor, actual } => {
                write!(
                    f,
                    "stream confidence floor breached: actual {actual:.3} below required {floor:.3}"
                )
            }
            Self::TokenLimitExceeded { limit, used } => {
                write!(f, "stream token limit exceeded: used {used} over limit {limit}")
            }
            Self::NotImplemented(what) => {
                write!(f, "interpreter does not yet support: {what}")
            }
            Self::MissingReturn => write!(f, "function ended without returning a value"),
            Self::ApprovalDenied(action) => {
                write!(f, "approval denied for action `{action}`")
            }
            Self::Timeout { milliseconds } => write!(f, "timed out after {milliseconds}ms"),
            // The sentence the caller is answered with, from one copy.
            Self::RequestTimeLimit { seconds } => f.write_str(&corvid_runtime::request_limit::late_sentence(*seconds)),
            Self::StepLimit => write!(f, "the evaluation used its whole step budget"),
            Self::CallsNestTooDeep { limit } => f.write_str(&corvid_runtime::call_depth::calls_nested_too_deep(*limit)),
            Self::CallerLacksAuthority { action, caller, missing } => {
                f.write_str(&corvid_runtime::route_policy::lacks_authority(action, caller, missing))
            }
            Self::RefusedForTestCaller { action, refusal } => match refusal {
                TestCallerRefusal::SignedOut => write!(f, "`{action}` was refused: nobody is signed in"),
                TestCallerRefusal::Lacks { who, missing } => write!(f, "`{action}` was refused: {who} lacks {missing}"),
            },
            Self::DispatchFailed(msg) => write!(f, "call dispatch failed: {msg}"),
            Self::Runtime(err) => write!(f, "{err}"),
            Self::Marshal(msg) => write!(f, "marshalling error: {msg}"),
            Self::UnusableReply(msg) => write!(f, "unusable reply: {msg}"),
            Self::Other(m) => f.write_str(m),
        }
    }
}

impl fmt::Display for InterpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}..{}] {}", self.span.start, self.span.end, self.kind)
    }
}
