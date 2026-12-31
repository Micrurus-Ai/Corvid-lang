//! The pending outage of native code (recoverable failures TE-3).
//!
//! A runtime entry point that meets a failure either stops the program,
//! as it always has, or, when the failure is an outage and the program
//! can catch one, holds it here and returns zero bits. Compiled code
//! tests the slot after each call that can fail: it unwinds through its
//! callers by their ordinary returns until a `try ... else` takes the
//! outage, or the generated entry point finds it and stops the program
//! with the message it would have printed at the failing call.
//!
//! A program with no `try` that can catch an outage never turns holding
//! on, so it stops at the failing call exactly as before. See
//! `docs/proposals/native-recoverable-failures.md`.

#![deny(clippy::undocumented_unsafe_blocks)]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

static CATCHING: AtomicBool = AtomicBool::new(false);
static PENDING: Mutex<Option<Held>> = Mutex::new(None);

/// A held outage: the line it stops the program with, and, for a
/// timeout, the stack position of the deadline that fired.
struct Held {
    message: String,
    deadline: Option<usize>,
    /// What a `try ... else failure -> ...` fallback reads of it; `None`
    /// for a cancellation, which no `try` takes.
    caught: Option<Caught>,
    /// A failure that is not an outage, held because the call came from a
    /// library's host, which reads it as the call's status (library
    /// failures LF-1). No `try` takes it.
    stop: Option<LibraryStop>,
    /// The declared limit it is, when it is one, which a served stream
    /// answers with its own code.
    typed: Option<crate::public_failure_text::TypedStop>,
    /// What stopped it in the interpreter's words, when those are not the
    /// message without its opening: what a row `show_each` could not draw
    /// records ([`take_row_stop`]).
    reason: Option<String>,
    /// Whether a row `show_each` draws may take it in its place: a fault
    /// of the row's own. A limit (calls nested too deep) is not the row's
    /// and still stops the page, as on the interpreter.
    rows_own: bool,
}

impl Held {
    /// A parallel arm stopped because its group was cancelled. It unwinds
    /// like an outage, but no `try` takes it, since a cancellation is not
    /// an outage on the interpreter either.
    fn cancelled(&self) -> bool {
        self.caught.is_none() && self.stop.is_none()
    }
}

/// What stopped a library call, for the status its host reads.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum LibraryStop {
    /// An `approve` the approver or host refused, with its arguments.
    ApprovalDenied { label: String, args: Vec<serde_json::Value> },
    /// The agent's `@budget` ran out.
    BudgetExceeded,
    /// Any other failure.
    Error,
}

/// A failure that ended a library call, taken from the slot by the catalog
/// invoker that maps it to the call's status.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LibraryFailure {
    pub message: String,
    pub stop: LibraryStop,
}

/// An outage as a fallback reads it (failure values FV-2): its kind, the
/// call that failed by its declared name, and the runtime's message with
/// every secret the run's trace redacts replaced, as the interpreter's
/// `Failure` holds them.
#[derive(Debug, Clone)]
pub(crate) struct Caught {
    kind: corvid_ast::FailureKind,
    call: String,
    message: String,
    /// What a fallback that takes this outage says on standard error, in
    /// the interpreter's words ([`corvid_outage_taken_by_fallback`]): for a
    /// question nobody recorded an answer for, the notice with the question
    /// and the line to paste. Another failure a fallback should name sets
    /// its own sentence here.
    said_by_fallback: Option<String>,
}

impl Caught {
    pub(crate) fn new(kind: corvid_ast::FailureKind, call: impl Into<String>, message: &str) -> Self {
        let message = match super::state::bridge_if_initialized() {
            Some(bridge) => bridge.corvid_runtime().tracer().redact_text(message),
            None => message.to_string(),
        };
        Self { kind, call: call.into(), message, said_by_fallback: None }
    }

    /// This outage, with what a fallback that takes it says on standard
    /// error ([`corvid_outage_taken_by_fallback`]).
    pub(crate) fn said_by_fallback(self, said: String) -> Self {
        Self { said_by_fallback: Some(said), ..self }
    }

    /// The `Failure` record's JSON, decoded into the native record by the
    /// plan compiled code passes ([`corvid_outage_failure`]).
    fn record_json(&self) -> serde_json::Value {
        serde_json::json!({
            "kind": corvid_public_json::variant_json("FailureKind", self.kind.name(), Vec::new()),
            "call": self.call,
            "message": self.message,
        })
    }
}

/// 1 while a failure is held in the slot, 0 otherwise. Compiled code tests
/// it with one load after each call or operation that can fail, instead of
/// calling into the runtime and taking the slot's lock (library failures
/// LF-3, which test after every integer operation in a library). Every
/// change to the slot goes through [`pending`], whose guard writes it.
#[no_mangle]
pub static corvid_outage_flag: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// 1 while compiled code runs an operation the expansion hoisted, with the
/// slot test right after it (library failures LF-3c). A runtime operation
/// that fails then may hold its failure and return a placeholder, because
/// nothing reads that placeholder before the test unwinds; anywhere else
/// it stops, since the code after it would use the placeholder.
#[no_mangle]
pub static corvid_runtime_may_hold: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// A value a failed runtime operation returns while its failure is held;
/// never read, since the slot test after the operation unwinds first.
pub(crate) trait Placeholder {
    fn placeholder() -> Self;
}

impl Placeholder for i64 {
    fn placeholder() -> Self {
        0
    }
}

/// A null object pointer (a tensor), which release ignores.
impl Placeholder for *mut std::ffi::c_void {
    fn placeholder() -> Self {
        std::ptr::null_mut()
    }
}

/// A fresh empty String, which the caller owns and releases.
impl Placeholder for crate::abi::CorvidString {
    fn placeholder() -> Self {
        super::strings::string_from_rust(String::new())
    }
}

/// A runtime operation's failure: held inside a library call when the
/// compiled code tests the slot right after the operation, else the
/// program stops with `corvid: runtime error: <error>`, as it always has.
pub(crate) fn held_or_trap<T: Placeholder>(error: &dyn std::fmt::Display) -> T {
    if hold_runtime_error(error) {
        return T::placeholder();
    }
    super::native_scalar::runtime_trap(&error)
}

/// Hold a runtime operation's failure when the compiled code tests the
/// slot right after the operation inside a library call, returning
/// whether it was held; the caller then returns a value nobody reads.
/// When it returns false the caller stops the program as it always has.
pub(crate) fn hold_runtime_error(error: &dyn std::fmt::Display) -> bool {
    hold_runtime_error_because(error, None)
}

/// [`held_or_trap`] for a failure the interpreter counts as arithmetic (a
/// `Decimal`, currency, time or number method's), so a row `show_each`
/// could not draw records it in the interpreter's words.
pub(crate) fn held_or_trap_arithmetic<T: Placeholder>(error: &dyn std::fmt::Display) -> T {
    if hold_arithmetic_error(error, &error.to_string()) {
        return T::placeholder();
    }
    super::native_scalar::runtime_trap(&error)
}

/// [`hold_runtime_error`] for a failure the interpreter counts as
/// arithmetic, `sentence` in its words, printed as `error` says it.
pub(crate) fn hold_arithmetic_error(error: &dyn std::fmt::Display, sentence: &str) -> bool {
    hold_runtime_error_because(error, Some(crate::arithmetic_error::reason(sentence)))
}

fn hold_runtime_error_because(error: &dyn std::fmt::Display, reason: Option<String>) -> bool {
    if corvid_runtime_may_hold.load(Ordering::Acquire) == 1 && super::library_lock::holds_stops() {
        fail_stop_because(format!("corvid: runtime error: {error}"), LibraryStop::Error, None, reason);
        return true;
    }
    false
}

/// Whether a library call's failure is already held (library failures
/// LF-3c): an argument outside its parameter's refinement, checked before
/// a tool or prompt call in the same statement. The call then returns at
/// once without running, since a tool's effect or a model's cost cannot be
/// taken back, and the test after it unwinds.
pub(crate) fn library_stop_held() -> bool {
    corvid_outage_flag.load(Ordering::Acquire) == 1 && pending().as_ref().is_some_and(|held| held.stop.is_some())
}

/// A compound assignment to a map key the map lacks (`counts[k] += 1`),
/// for a map keyed by text. Inside a library call whose code tests the
/// slot next, the stop is held for the host and this returns 1;
/// otherwise the program stops with the interpreter's sentence
/// ([`crate::missing_map_key::sentence`]) and this does not return.
///
/// # Safety
/// `key` must be a live Corvid String.
#[no_mangle]
pub unsafe extern "C" fn corvid_missing_map_key_stop(key: crate::abi::CorvidString) -> u8 {
    // SAFETY: the caller promises `key` is a live Corvid string.
    let key = unsafe { super::strings::borrow_corvid_string(&key) };
    missing_map_key_stop(&crate::shown_text::shown_text(&key))
}

/// [`corvid_missing_map_key_stop`] for a map whose keys are held as their
/// value: an `Int` (`key_kind` 0) or a `Bool` (1), shown bare as the
/// interpreter shows it.
#[no_mangle]
pub extern "C" fn corvid_missing_map_value_key_stop(key_kind: i64, key: i64) -> u8 {
    let shown = if key_kind == corvid_abi::equality::EqualityLayout::Bool as i64 { (key != 0).to_string() } else { key.to_string() };
    missing_map_key_stop(&shown)
}

fn missing_map_key_stop(shown: &str) -> u8 {
    let sentence = crate::missing_map_key::sentence(shown);
    if hold_runtime_error(&sentence) {
        return 1;
    }
    super::native_scalar::runtime_trap(&sentence)
}

/// The slot, locked; the flag follows it when the guard is released.
struct Slot(std::sync::MutexGuard<'static, Option<Held>>);

impl std::ops::Deref for Slot {
    type Target = Option<Held>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Slot {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        corvid_outage_flag.store(u8::from(self.0.is_some()), Ordering::Release);
    }
}

fn pending() -> Slot {
    Slot(PENDING.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
}

/// A failure at a runtime entry point. `message` is the full line the
/// program prints if it stops; `caught` is the outage it is, if it is one.
/// An outage is held when the program can catch one, and the caller then
/// returns zero bits; anything else, and any outage in a program that
/// cannot catch it, stops the program now.
pub(crate) fn fail(message: String, caught: Option<Caught>) {
    fail_held(message, None, caught, None, None);
}

/// [`fail`] for a failure shown at its call ([`shown_at`]): `shown` is the
/// lines it prints and the words the run's trace records.
pub(crate) fn fail_shown(shown: (String, Option<String>), caught: Option<Caught>) {
    fail_held(shown.0, shown.1, caught, None, None);
}

/// [`fail`] for a declared limit the program reached, `typed`, which a
/// served stream answers with its own code before the program stops.
pub(crate) fn fail_typed(message: String, typed: crate::public_failure_text::TypedStop) {
    fail_held(message, None, None, None, Some(typed));
}

/// A failure that is not an outage, of kind `stop`: held inside a call a
/// library's host made through the catalog, which returns it as the call's
/// status (library failures LF-1); anywhere else it stops the program
/// with `message`, as it always has.
pub(crate) fn fail_stop(message: String, stop: LibraryStop) {
    fail_stop_typed(message, stop, None);
}

/// [`fail_stop`] for a declared limit, `typed`, the program reached.
pub(crate) fn fail_stop_typed(message: String, stop: LibraryStop, typed: Option<crate::public_failure_text::TypedStop>) {
    fail_stop_because(message, stop, typed, None)
}

/// A limit the program reached in held code, such as calls nested too
/// deep: held, so the code unwinds exactly, but never taken by a row
/// `show_each` draws, since a limit is not a fault of the row's own.
pub(crate) fn fail_limit(message: String) {
    fail_stop_held(message, LibraryStop::Error, None, None, false)
}

/// [`fail_stop_typed`], with what stopped it in the interpreter's words,
/// `reason`, when those are not `message` without its opening.
fn fail_stop_because(message: String, stop: LibraryStop, typed: Option<crate::public_failure_text::TypedStop>, reason: Option<String>) {
    fail_stop_held(message, stop, typed, reason, true)
}

fn fail_stop_held(
    message: String,
    stop: LibraryStop,
    typed: Option<crate::public_failure_text::TypedStop>,
    reason: Option<String>,
    rows_own: bool,
) {
    if super::library_lock::holds_stops() {
        let mut slot = pending();
        if slot.is_none() {
            *slot = Some(Held { message, deadline: None, caught: None, stop: Some(stop), typed, reason, rows_own });
        }
        return;
    }
    stop_program_saying(&message, reason.as_deref().unwrap_or(said_without_opening(&message)), typed)
}

use super::stop_place::StopPlace;

/// End the program on a failure nothing caught, `message` the whole of
/// what it prints: a served stream answers it first, by its declared
/// limit's code when it is one, and the message goes to standard error.
/// Every runtime error that stops a program ends here, so a served
/// action's call is ended on its person's record, and charged, by the run
/// itself ([`super::route_runner_exports::answer_stop`]). The run's trace
/// records `message` without the opening it is written with
/// ([`said_without_opening`]), every line of it; a stop that prints more
/// than its words, a place or a hint, says its words apart through
/// [`stop_program_saying`].
pub(crate) fn stop_program(message: &str, typed: Option<crate::public_failure_text::TypedStop>) -> ! {
    stop_program_saying(message, said_without_opening(message), typed)
}

/// [`stop_program`], printing `printed` and recording `words`: the words
/// the program stopped with, as the interpreter records them, apart from
/// where in the source it stopped or what a server's log adds.
pub(crate) fn stop_program_saying(printed: &str, words: &str, typed: Option<crate::public_failure_text::TypedStop>) -> ! {
    // Another thread is ending the process: its answer and line are the run's.
    super::process_end::hold_if_ended_elsewhere();
    // The run's trace ends as the interpreter's does: every agent still
    // open, then the run, failed with the words the program stopped with.
    crate::native_trace::run_stopped(words);
    let status = super::route_runner_exports::answer_stop(typed).unwrap_or(1);
    say!("{printed}");
    super::process_end::end_process(status);
}

/// Stop with a held failure: its message printed, its words recorded.
fn stop_held(held: Held) -> ! {
    let words = held.reason.clone().unwrap_or_else(|| said_without_opening(&held.message).to_string());
    stop_program_saying(&held.message, &words, held.typed)
}

/// A stop's `message` without the opening every stop that is not at a
/// place is written with (`corvid: runtime error: ` or `corvid: `): its
/// words, every line of them.
fn said_without_opening(message: &str) -> &str {
    ["corvid: runtime error: ", "corvid: "].iter().find_map(|opening| message.strip_prefix(opening)).unwrap_or(message)
}

/// A list read past its end, at `place` (a [`StopPlace`] record's
/// address, or 0). The interpreter's words (`corvid_vm::errors`), so a
/// program stops with the same lines on both engines.
///
/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_list_bounds_error(index: i64, length: i64, place: i64) {
    let sentence = format!("index {index} out of bounds for list of length {length}");
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    unsafe { StopPlace::at(place) }.stop(&sentence, &sentence)
}

/// Integer arithmetic failed in code compiled to hold its stops (a
/// library's call, and a calc a `show_each` row reaches): `kind` 1 is an
/// overflow (the smallest Int divided by -1 included), 2 a division by
/// zero, 3 a modulo by zero, 4 a Float that cannot become an Int; `place`
/// is where the operation is written (a [`StopPlace`] record's address,
/// or 0). The words are the interpreter's. Inside a library's call or a
/// row the failure is held, and the test the expansion placed after the
/// operation unwinds before its result is used; anywhere else the program
/// stops at its place, as `corvid_runtime_fail` stops it.
///
/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_library_arithmetic_failed(kind: i64, place: i64) {
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    hold_arithmetic_failure(arithmetic_failure(kind), unsafe { StopPlace::at(place) });
}

/// Hold an arithmetic failure an operation hoisted in held code had, in
/// `sentence`'s words, as [`corvid_library_arithmetic_failed`] holds one:
/// inside a library's call or a row it is held without the line, as a
/// library's host has always read it; anywhere else the program stops at
/// its place, as code that does not hold stops.
pub(crate) fn hold_arithmetic_failure(sentence: &str, place: StopPlace) {
    if super::library_lock::holds_stops() {
        let reason = crate::arithmetic_error::reason(sentence);
        fail_stop_because(format!("corvid: runtime error: {sentence}"), LibraryStop::Error, None, Some(reason));
        return;
    }
    place.stop_arithmetic(sentence)
}

/// What an arithmetic failure of `kind` is, in words. The one table for
/// a program and a library, numbered as the code generator numbers them.
fn arithmetic_failure(kind: i64) -> &'static str {
    match kind {
        1 => "integer overflow",
        2 => "division by zero",
        3 => "modulo by zero",
        4 => crate::number_methods::FLOAT_TO_INT_FAILURE,
        _ => "integer arithmetic failed",
    }
}

/// A compiled program's arithmetic failed: say what failed, in the
/// interpreter's words and at its place (a [`StopPlace`] record's address,
/// or 0 when the program was not compiled from its sources), and stop.
///
/// # Safety
/// `place` is 0 or a record code generation wrote (`StopPlace::at`).
#[no_mangle]
pub unsafe extern "C" fn corvid_runtime_fail(kind: i64, place: i64) {
    // SAFETY: `place` is 0 or a record code generation wrote, as this
    // function requires.
    unsafe { StopPlace::at(place) }.stop_arithmetic(arithmetic_failure(kind))
}

/// A list index out of bounds inside a library call (LF-3b), held as
/// [`corvid_library_arithmetic_failed`] holds an arithmetic failure, with
/// the message a program stops with.
#[no_mangle]
pub extern "C" fn corvid_library_index_failed(index: i64, length: i64) {
    fail_stop(format!("corvid: runtime error: index {index} out of bounds for list of length {length}"), LibraryStop::Error);
}

/// The stop a row `show_each` drew was held with, cleared from the slot:
/// the line a stopped program prints, and what stopped it in the
/// interpreter's words when those differ from that line.
pub(crate) fn take_row_stop() -> Option<(String, Option<String>)> {
    let mut slot = pending();
    if slot.as_ref().is_some_and(|held| !held.rows_own) {
        // Not the row's to take. Inside a library's call it stays held and
        // unwinds to the host as the call's failure; anywhere else the
        // program stops with it, as the interpreter stops the page.
        if super::library_lock::in_catalog_call() {
            return None;
        }
        let held = slot.take().expect("checked above");
        drop(slot);
        stop_held(held);
    }
    slot.take().map(|held| (held.message, held.reason))
}

/// The failure that ended a library call, if one did, cleared from the
/// slot. An outage nothing caught is an error.
pub(crate) fn take_library_failure() -> Option<LibraryFailure> {
    pending().take().map(|held| LibraryFailure { message: held.message, stop: held.stop.unwrap_or(LibraryStop::Error) })
}

/// Called by an exported agent's wrapper in a library after the agent
/// returns: 1 when a failure is held, and the wrapper returns zero bits; 0
/// when nothing failed. Inside a catalog call the invoker takes the failure
/// as the call's status. The outermost call a host made directly hands it
/// to `corvid_last_failure` (LF-2c); a nested one leaves it held, so the
/// Corvid code that called back into the host unwinds with it.
#[no_mangle]
pub extern "C" fn corvid_library_failed() -> i64 {
    if pending().is_none() {
        return 0;
    }
    if super::library_lock::in_outermost_direct_call() {
        if let Some(failure) = take_library_failure() {
            super::last_failure::record(failure);
        }
        return 1;
    }
    if super::library_lock::in_catalog_call() {
        return 1;
    }
    let held = pending().take().expect("checked above");
    stop_held(held)
}

/// [`fail`] for an error the runtime classifies, from the call `call`: its
/// kind is the one outage rule's, and a timeout remembers the deadline
/// that fired, so only the `try` that set it, or one inside it, catches
/// it.
/// The exit status of a durable job's run that waits for something outside
/// the program, such as a provider's batch: `EX_TEMPFAIL`, "try again
/// later" (native durable jobs ND-1). Any other failure exits 1.
pub const JOB_WAIT_EXIT: i32 = 75;

/// A durable job's run waits (`RuntimeError::JobWaiting`): its worker
/// releases the job until `until_ms`, as the interpreter's worker does.
/// The outcome is recorded (`JobOutcome::Wait`) and the run exits with
/// [`JOB_WAIT_EXIT`]. Every model and tool call it made is already in the
/// job's journal, so the next run repeats none.
fn wait_for_job(until_ms: u64, reason: &str) -> ! {
    super::durable_job::record(&crate::worker_pool::JobOutcome::Wait { until_ms, reason: reason.to_string() });
    super::process_end::end_process(JOB_WAIT_EXIT)
}

/// [`fail_error`] for a call whose place in the source is known
/// ([`shown_at`]).
pub(crate) fn fail_error_at(message: String, error: &crate::RuntimeError, call: &str, place: Option<&str>) {
    let (printed, words) = shown_at(message, call, place);
    fail_error_saying(printed, words, error, call);
}

/// The lines a built program prints when a failure of the call `call` ends
/// it, given `message`, the line it has always printed, and `place`, the
/// lines that show where the call is written: `error:` and what failed,
/// then the place, as the interpreter prints a run error. A failure a
/// library's host reads, or a row holds, keeps `message`, the words its
/// reader has always had, and so does a call with no place.
///
/// What failed is `message` without the name the native line opens with
/// (``corvid: `fetch`: ``, ``corvid: prompt `summarize`: `` or
/// `corvid: `), which the interpreter does not print. It is returned
/// beside the lines, as the words the run's trace records, apart from the
/// place; a failure a library's host reads, or a row holds, has none.
pub(crate) fn shown_at(message: String, call: &str, place: Option<&str>) -> (String, Option<String>) {
    if super::library_lock::holds_stops() {
        return (message, None);
    }
    let what = [format!("corvid: `{call}`: "), format!("corvid: prompt `{call}`: "), "corvid: ".to_string()]
        .iter()
        .find_map(|opening| message.strip_prefix(opening.as_str()))
        .unwrap_or(&message)
        .to_string();
    match place {
        Some(place) => (format!("error: {what}\n{}", place.trim_end_matches('\n')), Some(what)),
        None => (message, Some(what)),
    }
}

/// The place code generation embedded for a call (`place`, `place_len`
/// bytes of static text), or `None` when it embedded none.
///
/// # Safety
/// `place` is null, or points at `place_len` bytes that live as long as
/// the program, as static data in the binary does.
pub(crate) unsafe fn static_place(place: *const u8, place_len: i64) -> Option<&'static str> {
    if place.is_null() || place_len <= 0 {
        return None;
    }
    // SAFETY: `place` is non-null here, and the caller promises
    // `place_len` bytes at it that live as long as the program.
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(place, place_len as usize) }).ok()
}

pub(crate) fn fail_error(message: String, error: &crate::RuntimeError, call: &str) {
    fail_error_saying(message, None, error, call)
}

/// [`fail_error`], with the words the run's trace records when they are not
/// `message` without its opening ([`shown_at`]).
fn fail_error_saying(message: String, words: Option<String>, error: &crate::RuntimeError, call: &str) {
    if let crate::RuntimeError::JobWaiting { until_ms, reason } = error {
        wait_for_job(*until_ms, reason);
    }
    let deadline = matches!(error, crate::RuntimeError::TimedOut { .. })
        .then(|| DEADLINES.with(|stack| stack.borrow().last().map(|d| d.owner)))
        .flatten();
    let caught = error.outage_kind().map(|kind| Caught {
        said_by_fallback: match error {
            crate::RuntimeError::NoRecordedAnswer { message, .. } => Some(crate::llm::recorded::fallback_notice(message)),
            _ => None,
        },
        ..Caught::new(kind, call, &error.to_string())
    });
    let typed = match error {
        crate::RuntimeError::TimedOut { milliseconds } => Some(crate::public_failure_text::TypedStop::Timeout { milliseconds: *milliseconds }),
        _ => None,
    };
    fail_held(message, words, caught, deadline, typed);
}

fn fail_held(
    message: String,
    reason: Option<String>,
    caught: Option<Caught>,
    deadline: Option<usize>,
    typed: Option<crate::public_failure_text::TypedStop>,
) {
    // A library's host reads an outage nothing in the program catches as
    // the call's status, like any other failure (LF-1).
    if caught.is_some() && (CATCHING.load(Ordering::Relaxed) || super::library_lock::in_catalog_call()) {
        let mut slot = pending();
        if slot.is_none() {
            *slot = Some(Held { message, deadline, caught, stop: None, typed, reason, rows_own: false });
        }
        return;
    }
    if caught.is_none() {
        return fail_stop_because(message, LibraryStop::Error, typed, reason);
    }
    stop_program_saying(&message, reason.as_deref().unwrap_or(said_without_opening(&message)), typed)
}

/// What compiled code reads through the thread's slots that belongs to one
/// arm of a group running at once (native parallel arms): its deadlines and
/// the outage it is unwinding. Arms take turns on the one native thread, so
/// the scheduler swaps an arm's slots in when it resumes the arm and out
/// when the arm suspends or ends. Without that, an outage unwinding out of
/// one arm would be seen by the next arm to check after a call.
pub(crate) struct ArmSlots {
    deadlines: Vec<Deadline>,
    held: Option<Held>,
}

impl ArmSlots {
    /// The slots a new arm starts with: the deadlines of the code that
    /// starts it, since a `try ... timeout` around the group bounds each
    /// arm, and no outage.
    pub(crate) fn inherited() -> Self {
        Self { deadlines: DEADLINES.with(|stack| stack.borrow().clone()), held: None }
    }

    /// Whether the arm ended unwinding a cancellation: its group stopped it.
    pub(crate) fn cancelled(&self) -> bool {
        self.held.as_ref().is_some_and(Held::cancelled)
    }

    /// What the arm's gate stopped it with, when it ended unwinding a
    /// cancellation: what was not done, and why.
    pub(crate) fn cancellation(&self) -> Option<&str> {
        self.held.as_ref().filter(|held| held.cancelled()).map(|held| held.message.as_str())
    }

    /// Takes the outage the arm ended unwinding, whole, so its group can
    /// raise it in the code that started the group. A cancellation is not
    /// one and stays.
    pub(crate) fn take_outage(&mut self) -> Option<HeldOutage> {
        if self.held.as_ref().is_some_and(|held| !held.cancelled()) {
            self.held.take().map(HeldOutage)
        } else {
            None
        }
    }
}

/// The line a held failure stops the program with, when one is held: a
/// route runner that reads a stream itself, as a compiled loop does,
/// answers the failure before it stops.
pub(crate) fn held_message() -> Option<(String, Option<crate::public_failure_text::TypedStop>)> {
    if corvid_outage_flag.load(Ordering::Acquire) == 0 {
        return None;
    }
    pending().as_ref().map(|held| (held.message.clone(), held.typed))
}

/// An outage taken whole out of the arm it unwound, with the deadline it
/// belongs to, so a timeout is caught by exactly the `try` that would
/// catch it had the call been made outside the arm.
pub(crate) struct HeldOutage(Held);

impl HeldOutage {
    pub(crate) fn message(&self) -> &str {
        &self.0.message
    }
}

/// Raises `outage` in the running code, as if the call that failed in an
/// arm had failed here: held when the program can catch outages, and
/// otherwise the program stops with its message, as at any failing call.
pub(crate) fn raise_outage(outage: HeldOutage) {
    let held = outage.0;
    match held.stop {
        Some(stop) => fail_stop_typed(held.message, stop, held.typed),
        None => fail_held(held.message, held.reason, held.caught, held.deadline, held.typed),
    }
}

/// Stops the parallel arm running now: holds a cancellation in its slot, so
/// compiled code unwinds to the arm's top by its ordinary early returns, as
/// it does for an outage, releasing what each frame owns. Only an arm's
/// gate calls this, and an arm always unwinds, so it holds whether or not
/// the program can catch outages.
pub(crate) fn hold_cancellation(message: String) {
    let mut slot = pending();
    if slot.is_none() {
        *slot = Some(Held { message, deadline: None, caught: None, stop: None, typed: None, reason: None, rows_own: false });
    }
}

/// Whether the code running now is unwinding a cancellation: a parallel
/// arm its group stopped, or a streaming agent's body whose stream was let
/// go. Compiled code reads the outage flag instead; tests ask this.
#[cfg(test)]
pub(crate) fn cancellation_held() -> bool {
    pending().as_ref().is_some_and(Held::cancelled)
}

/// Puts `slots` in place of the running code's own, and returns those.
pub(crate) fn swap_arm_slots(slots: ArmSlots) -> ArmSlots {
    let deadlines = DEADLINES.with(|stack| std::mem::replace(&mut *stack.borrow_mut(), slots.deadlines));
    let held = std::mem::replace(&mut *pending(), slots.held);
    ArmSlots { deadlines, held }
}

/// Called once by the generated entry point of a program that has a
/// `try` able to catch an outage.
#[no_mangle]
pub extern "C" fn corvid_outage_catching() {
    CATCHING.store(true, Ordering::Relaxed);
}

/// 1 when an outage is unwinding, 0 otherwise.
#[no_mangle]
pub extern "C" fn corvid_outage_pending() -> i64 {
    i64::from(pending().is_some())
}

/// 1 when an outage is unwinding that the `try` which read `depth` from
/// [`corvid_deadline_depth`] at its start may catch: any outage but a
/// timeout of a deadline set outside it. On the interpreter an outer
/// try's timeout cancels everything inside it, so no inner `try` sees it.
#[no_mangle]
pub extern "C" fn corvid_outage_pending_for(depth: i64) -> i64 {
    i64::from(
        pending()
            .as_ref()
            .is_some_and(|held| held.caught.is_some() && held.deadline.is_none_or(|owner| owner as i64 >= depth)),
    )
}

/// The `Failure` record of the outage a `try ... else failure -> ...` is
/// taking, built through the decode plan of the native `Failure` record,
/// before compiled code clears the slot.
///
/// # Safety
/// `plan`, `plan_len` and `typeinfos` describe the native `Failure` record,
/// as for `corvid_json_decode_typed`.
#[no_mangle]
pub unsafe extern "C" fn corvid_outage_failure(plan: *const u8, plan_len: i64, typeinfos: *const *const std::ffi::c_void) -> i64 {
    let json = pending()
        .as_ref()
        .and_then(|held| held.caught.as_ref().map(Caught::record_json))
        .expect("internal compiler error: a fallback read a failure with no outage held");
    // SAFETY: the caller promises the plan describes the native `Failure`
    // record.
    unsafe { super::typed_json::native_value_from_json(&json, plan, plan_len, typeinfos) }
}

/// A `try` took the outage: forget it.
#[no_mangle]
pub extern "C" fn corvid_outage_clear() {
    pending().take();
}

/// A `try`'s `else` took the outage and answers in its place: forget it,
/// and when it was a question nobody recorded an answer for, say that a
/// fallback answered it, with the question and the line to paste, in the
/// interpreter's words. Before a retry, or when an `Err` stands, compiled
/// code calls [`corvid_outage_clear`], which says nothing, as the
/// interpreter says nothing then.
#[no_mangle]
pub extern "C" fn corvid_outage_taken_by_fallback() {
    let held = pending().take();
    if let Some(said) = held.and_then(|held| held.caught).and_then(|caught| caught.said_by_fallback) {
        say!("{said}");
    }
}

/// An outage that nothing caught: stop with the failing call's message,
/// as the program would have stopped at the call itself. Called by the
/// generated entry points after the program returns, and after a call
/// whose position cannot unwind.
#[no_mangle]
pub extern "C" fn corvid_outage_stop_if_pending() {
    let held = pending().take();
    if let Some(held) = held {
        stop_held(held);
    }
}

/// The deadlines of the `try ... timeout` attempts native code is inside,
/// innermost last, with the milliseconds each was given (TE-3e). Native
/// code runs on one thread, so the stack is that thread's; each arm of a
/// group running at once has its own, swapped in while it runs
/// ([`ArmSlots`]).
#[derive(Clone)]
struct Deadline {
    at: std::time::Instant,
    milliseconds: u64,
    /// The stack position of the deadline that sets this one's time: its
    /// own, or an outer one that is nearer.
    owner: usize,
}

thread_local! {
    static DEADLINES: std::cell::RefCell<Vec<Deadline>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Start an attempt that must finish within `milliseconds`. A nested
/// deadline never extends an outer one: the nearer of the two applies.
#[no_mangle]
pub extern "C" fn corvid_deadline_begin(milliseconds: i64) {
    let milliseconds = milliseconds.max(0) as u64;
    DEADLINES.with(|stack| {
        let mut stack = stack.borrow_mut();
        let mut at = std::time::Instant::now() + std::time::Duration::from_millis(milliseconds);
        let mut reported = milliseconds;
        let mut owner = stack.len();
        if let Some(outer) = stack.last() {
            if outer.at < at {
                at = outer.at;
                reported = outer.milliseconds;
                owner = outer.owner;
            }
        }
        stack.push(Deadline { at, milliseconds: reported, owner });
    });
}

/// How many deadlines are active: a `try` reads this when it starts,
/// and [`corvid_outage_pending_for`] compares a timeout's deadline to it.
#[no_mangle]
pub extern "C" fn corvid_deadline_depth() -> i64 {
    DEADLINES.with(|stack| stack.borrow().len() as i64)
}

/// End the innermost attempt's deadline. Compiled code ends every attempt
/// it begins, on each path out of it; a `try ... timeout` whose body
/// could leave by `?` is refused natively.
#[no_mangle]
pub extern "C" fn corvid_deadline_end() {
    DEADLINES.with(|stack| {
        stack.borrow_mut().pop();
    });
}

/// Run `call` on the runtime's tokio handle within the innermost
/// deadline, if any: a call that does not finish in time is
/// `RuntimeError::TimedOut`, an outage.
pub(crate) fn within_deadline<T: 'static>(
    handle: &tokio::runtime::Handle,
    call: impl std::future::Future<Output = Result<T, crate::RuntimeError>>,
) -> Result<T, crate::RuntimeError> {
    let deadline = DEADLINES.with(|stack| stack.borrow().last().map(|d| (d.at, d.milliseconds)));
    match deadline {
        None => super::wait(handle, call),
        Some((at, milliseconds)) => {
            let left = at.saturating_duration_since(std::time::Instant::now());
            super::wait(handle, async move { tokio::time::timeout(left, call).await })
                .unwrap_or(Err(crate::RuntimeError::TimedOut { milliseconds }))
        }
    }
}

/// Tests that use the process-wide holding switch and slot take turns
/// through this, here and in the arm scheduler's tests; a `fail` with
/// holding off would exit the test process.
#[cfg(test)]
pub(crate) fn tests_serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        super::tests_serial()
    }

    fn tool_failure(message: &str) -> Caught {
        Caught::new(corvid_ast::FailureKind::Tool, "lookup", message)
    }

    /// A failure that ends the program is shown at its call, in the
    /// interpreter's words: `error:`, what failed without the name the
    /// native line opens with, and the place. With no place it keeps the
    /// line it always had.
    #[test]
    fn a_stop_is_shown_at_its_call_in_the_interpreters_words() {
        let place = "  --> src/main.cor:5:12\n   |\n 5 |     said = summarize(text)\n   |            ^^^^^^^^^^^^^^^\n";
        let at = |message: &str, call: &str| shown_at(message.to_string(), call, Some(place)).0;
        let shown = format!("{}", place.trim_end());
        assert_eq!(at("corvid: `fetch`: tool `http` failed: refused", "fetch"), format!("error: tool `http` failed: refused\n{shown}"));
        assert_eq!(at("corvid: prompt `summarize`: the model is down", "summarize"), format!("error: the model is down\n{shown}"));
        assert_eq!(
            at("corvid: prompt `summarize` has no recorded answer", "summarize"),
            format!("error: prompt `summarize` has no recorded answer\n{shown}")
        );
        assert_eq!(shown_at("corvid: `fetch`: refused".into(), "fetch", None), ("corvid: `fetch`: refused".to_string(), Some("refused".to_string())));
    }

    /// A held outage keeps what a fallback reads of it: the kind the one
    /// outage rule gives, the call, and the message.
    #[test]
    fn a_held_outage_keeps_its_kind_call_and_message() {
        let _serial = serial();
        CATCHING.store(true, Ordering::Relaxed);
        fail_error("corvid: `slow`: timed out after 30ms".into(), &crate::RuntimeError::TimedOut { milliseconds: 30 }, "slow");
        let json = pending().as_ref().and_then(|held| held.caught.as_ref().map(Caught::record_json)).expect("held");
        assert_eq!(json["kind"]["variant"], "Timeout");
        assert_eq!(json["call"], "slow");
        assert_eq!(json["message"], "timed out after 30ms");
        corvid_outage_clear();
        CATCHING.store(false, Ordering::Relaxed);
    }

    #[test]
    fn an_outage_is_held_only_while_catching_and_a_clear_forgets_it() {
        let _serial = serial();
        // The exit paths cannot run in a unit test; holding and clearing can.
        CATCHING.store(true, Ordering::Relaxed);
        fail("corvid: `lookup`: first".into(), Some(tool_failure("first")));
        fail("corvid: `lookup`: second".into(), Some(tool_failure("second")));
        assert_eq!(corvid_outage_pending(), 1);
        assert_eq!(pending().as_ref().map(|held| held.message.as_str()), Some("corvid: `lookup`: first"), "the first outage is the one reported");
        corvid_outage_clear();
        assert_eq!(corvid_outage_pending(), 0);
        CATCHING.store(false, Ordering::Relaxed);
    }

    #[test]
    fn a_nested_deadline_never_extends_the_outer_one_and_ending_restores_it() {
        corvid_deadline_begin(50);
        corvid_deadline_begin(10_000);
        DEADLINES.with(|stack| {
            let stack = stack.borrow();
            assert_eq!(stack[1].milliseconds, 50, "the nearer deadline applies");
            assert!(stack[1].at <= stack[0].at);
        });
        corvid_deadline_end();
        DEADLINES.with(|stack| assert_eq!(stack.borrow().len(), 1));
        corvid_deadline_end();
        DEADLINES.with(|stack| assert!(stack.borrow().is_empty()));
    }

    #[test]
    fn an_outer_timeout_is_caught_only_by_the_try_that_set_it() {
        let _serial = serial();
        CATCHING.store(true, Ordering::Relaxed);
        let outer_try = corvid_deadline_depth();
        corvid_deadline_begin(30);
        let inner_try = corvid_deadline_depth();
        corvid_deadline_begin(10_000);
        // The inner call meets the outer deadline, the nearer one.
        fail_error("corvid: `slow`: timed out after 30ms".into(), &crate::RuntimeError::TimedOut { milliseconds: 30 }, "slow");
        assert_eq!(corvid_outage_pending_for(inner_try), 0, "the inner try does not own it");
        assert_eq!(corvid_outage_pending_for(outer_try), 1, "the outer try does");
        corvid_outage_clear();
        // Any other outage is the inner try's to catch.
        fail("corvid: `lookup`: down".into(), Some(tool_failure("down")));
        assert_eq!(corvid_outage_pending_for(inner_try), 1);
        corvid_outage_clear();
        corvid_deadline_end();
        corvid_deadline_end();
        CATCHING.store(false, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod said_without_opening_tests {
    use super::said_without_opening;

    /// The opening is left out, and every line after it is kept: a rule's
    /// message may hold a line break, and the value and the rule follow it.
    #[test]
    fn a_stop_is_recorded_with_every_line_of_its_words() {
        assert_eq!(said_without_opening("corvid: runtime error: division by zero, at line 2"), "division by zero, at line 2");
        assert_eq!(said_without_opening("corvid: the run's replay ended"), "the run's replay ended");
        assert_eq!(
            said_without_opening("corvid: runtime error: `Order.sku`: Use the format\nSKU-123456 (this value is \"x\", which `valid_sku` refuses)"),
            "`Order.sku`: Use the format\nSKU-123456 (this value is \"x\", which `valid_sku` refuses)"
        );
        assert_eq!(said_without_opening("held words"), "held words");
    }
}
