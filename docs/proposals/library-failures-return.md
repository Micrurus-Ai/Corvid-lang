# A library never takes its host down

**Status:** proposed 2026-12-03. No grammar change: nothing in Corvid source changes. This changes what a compiled library does when something fails inside it.
**Owner:** backend (Claude Code, Mac session).
**Builds on:** [`try ... else` in native code](native-recoverable-failures.md) (TE-3), whose pending slot and early-return unwinding this extends.

## The problem

A Corvid library (`corvid build --target cdylib` or `staticlib`) is loaded into a host process: a Python service, a C++ trading engine, a Swift app. Today, when something fails inside an agent the host calls, the library ends the whole host process:

- **A denied approval traps.** `corvid_approve_sync` returns `false` and the compiled code executes a trap (`TrapCode::unwrap_user(1)`): the host dies with `SIGILL`. Found building OA-2: an approver that says "no" at an `approve` inside the agent kills the program that asked. Only the check a library makes *before* the agent runs answers gracefully, with `CORVID_CALL_APPROVAL_REQUIRED`.
- **Checked arithmetic, refinements and unmatched values trap** (`INTEGER_OVERFLOW`, `unwrap_user(2)`, `unwrap_user(3)`): eleven trap sites in native lowering.
- **Runtime entry points exit or abort.** A tool or prompt failure that is not an outage, a budget stop, a replay divergence and an arithmetic error in a runtime-owned operation call `exit(1)` (seven places in `ffi_bridge`), so a library's failing tool ends its host.

A native *binary* is right to stop: that is a program reporting its own failure. A library is a guest. A guest that kills its host for a "no", an overflow or a failing tool cannot be trusted where failure is expensive, which is exactly where a library is most useful: flight software calling a planning agent, a payments engine calling a refund policy. It also contradicts the C ABI the library advertises, whose `CorvidCallStatus` already has `ApprovalRequired`, `BudgetExceeded` and `RuntimeError`.

## The design

The host sees no new API. Every failure inside a library call comes back as the status the C ABI already declares:

```c
CorvidCallStatus status = corvid_call_agent("issue_refund", args, len, &result, &result_len, &observation, &approval);
switch (status) {
    case CORVID_CALL_OK:                 /* result holds the JSON answer */
    case CORVID_CALL_APPROVAL_REQUIRED:  /* approval names the site that was refused */
    case CORVID_CALL_BUDGET_EXCEEDED:    /* the agent's @budget ran out */
    case CORVID_CALL_RUNTIME_ERROR:      /* result holds {"error": "integer overflow in `total * 100`"} */
}
/* in every case the host is still running, and the next call works */
```

How it works, reusing TE-3:

1. **Every failure is held in a library.** In a library build, a runtime entry point that fails holds the failure in the pending slot instead of exiting, whatever its kind, and returns zero bits, as TE-3 already does for an outage. The held failure keeps its kind: `ApprovalDenied { label, args }`, `BudgetExceeded`, or `Error { message }`. A binary keeps today's behaviour: it stops with the same message and status.
2. **`approve` is a call that can fail.** `corvid_approve_sync` holds `ApprovalDenied` instead of returning `false` to a trap. The outage plan counts an `approve` statement as a call that can fail, so the compiler emits the slot test after it and unwinds.
3. **Traps become held failures.** In a library, each trap block (overflow, refinement, unmatched value) calls `corvid_fail(kind, message)` and leaves by the same early return. The TE-3 expansion already hoists a call that can fail out of an expression into a statement it can unwind from; an arithmetic operation that can overflow is hoisted the same way, so every owned value is released by the drops the ownership pass places, and reference counts stay exact.
4. **The C entry point maps it.** After the compiled symbol returns, the catalog invoker takes the slot: `ApprovalDenied` becomes `CORVID_CALL_APPROVAL_REQUIRED` with the refused approval filled in, `BudgetExceeded` becomes `CORVID_CALL_BUDGET_EXCEEDED`, and anything else becomes `CORVID_CALL_RUNTIME_ERROR` with the message as `{"error": ...}`. The run's trace records the failure as the interpreter records it, so replay takes the same path.
5. **One call at a time.** The native heap is single-threaded: reference counts are plain integers (`runtime/alloc.c`: "Non-atomic refcount: Corvid is single-threaded today") and the collector's tracking lists are global. Yet nothing stops a host from calling `corvid_call_agent`, or an exported agent symbol, from two threads at once, which corrupts the heap; and the pending slot is one process-wide value, so one call's failure would surface in another. Every library entry point (the catalog's C API and each exported `pub extern "c"` agent) therefore takes one process-wide lock for the call. It is re-entrant, because a host callback the library calls (a tool registered from C) may call back into the library on the same thread. A host calling from many threads is served one call at a time, correctly, instead of racing. Found writing this proposal.

A native binary does not change: every failure still stops it with today's message and status.

## Alternatives considered

- **Catch the trap with a signal handler and `siglongjmp` to the C entry point.** No change to code generation, but it skips every drop between the trap and the entry point (the values leak, and the collector can never free them), jumps over Rust frames (undefined behaviour), and installs a process-wide `SIGILL`/`SIGTRAP` handler inside someone else's process. Refused.
- **Unwind with Rust panics through native frames (`extern "C-unwind"`, emitted unwind tables).** It needs no slot tests, but Cranelift frames have no landing pads for Corvid's drops, so owned values leak on every failure, and a panic crossing the C ABI into a host built without unwinding aborts anyway. Refused.
- **Run each library call on a child process.** Total isolation, but a process per call costs milliseconds, loses the library's warm state (models opened, connections pooled) and makes the C ABI's zero-copy results impossible. Refused.
- **Refuse to build a library whose agents can fail.** Honest, but nearly every agent can overflow or reach an approval, so it would refuse almost every library. Refused as a design; it is also not needed as a narrowing, since TE-3 already built the mechanism.

## Across the tiers

- **Backend:** a Corvid policy or agent embedded in a server written in another language is safe to embed. A refused refund, a spent budget or an overflow is a status the server handles, never a crash that takes down every request it was serving.
- **Frontend:** a browser or app shell that hosts a compiled library (the WebAssembly target follows the same rule in its own slice) shows the failure as a message, with the refused approval's label and arguments ready for an approval screen, because the status carries them.
- **AI:** an assistant acting through a library-hosted action gets "approval required for `IssueRefund`" as a typed answer it can relay to the person, rather than a dead tool. This is the shared-actions promise: the same action definition answers a person and an agent, in every host, without the host being able to crash.

## Slices

- [x] LF-0 (2026-12-03). One call at a time: a process-wide re-entrant lock around every library entry point, the catalog's C API and each exported agent's wrapper. Test: two host threads calling the same library in a loop under the leak detector finish with every count exact, where today they can corrupt the heap. This comes first: it is a memory-safety hole, not only a failure path. Built as `ffi_bridge/library_lock.rs`; `two_host_threads_calling_at_once_are_served_one_call_at_a_time` crashed the host in two of three runs with the lock turned off, and passes with it.
- [x] LF-1 (2026-12-03). Inside a call made through `corvid_call_agent`, a refused `approve`, a spent `@budget`, an outage nothing catches and any other runtime failure that went through the pending slot are held with their kind (`LibraryStop`) instead of stopping the host. The outage plan of a library build counts an `approve` as something that can fail, the expansion tests the slot after it, and the approval no longer traps. The exported agent's wrapper asks `corvid_library_failed` after the agent returns and returns zero bits without converting them; the catalog invoker maps the held failure to `ApprovalRequired` (naming the approval and the arguments it was asked with), `BudgetExceeded` or `RuntimeError`. A host that calls an exported symbol directly has no status to read, so a failure there still stops, as before; a way to read it is LF-2's. Test: `a_refusal_inside_the_agent_returns_approval_required_to_the_host`, where the approval's argument is computed inside the agent so only the approval itself can refuse it, and the next call on the same library succeeds.
- [ ] LF-2. Every `exit`/`abort` in `ffi_bridge` that a program can cause (tool and prompt failures that are not outages, budget stops, runtime-owned arithmetic, replay divergence) holds in a library. Internal errors that a program cannot cause (a corrupt canonical value) still abort, since continuing would be unsound. Test per kind: the host survives and reads the status.
- [x] LF-3a (2026-12-04). Integer `+ - * / %` and unary `-` hold in a library: the plan counts each as something that can fail (`OutagePlan::traps`), the expansion hoists it into its own `let` with the slot test after it, and its failure block calls `corvid_library_arithmetic_failed(kind)` and goes on (dividing by 1, so the hardware never faults) instead of trapping. An operation the expansion cannot hoist still traps. The slot test is now one load of the exported `corvid_outage_flag`, which the slot's guard keeps in step, instead of a call that takes the slot's lock; that also makes every native `try` test cheaper. Measured by `library_arithmetic_cost`: 3.23 ns per loop iteration in a binary and in a library (before the flag, the library took 18.9 ns, +489%). Test: `an_arithmetic_failure_inside_a_library_returns_a_runtime_error`.
- [x] LF-3b (2026-12-04). A list read out of bounds holds in a library: the plan counts a `List` index as something that can fail, the expansion hoists the read, and its failure block calls `corvid_library_index_failed(index, length)` and reads a zeroed stand-in slot instead of the list, so the element retained is NULL and nothing is read past the list. An index assignment still traps, since storing into the stand-in would leak the stored value. Test: `a_list_index_out_of_bounds_inside_a_library_returns_a_runtime_error`, for numbers and for strings. The unmatched-`match` trap stays: exhaustiveness is checked before lowering, so only a compiler bug reaches it.
- [x] LF-3c, first part (2026-12-04): a Float converted to an Int (`to_int`, `floor`, `ceil`, `round`) that is NaN, infinite or outside Int range holds in a library, hoisted like integer arithmetic; its failure block holds `expected a finite Float within Int range` and converts 0.0 instead, since the conversion itself traps on such a value. Test: `a_float_outside_int_range_inside_a_library_returns_a_runtime_error`.
- [x] LF-3c, Decimal and time (2026-12-08): a Decimal or time operation that fails (a division by zero, a value past its range) holds in a library. The plan counts operations on `Decimal`, `Duration`, `Instant` and `ZonedTime` as able to fail, the expansion hoists each, and lowering sets the exported byte `corvid_runtime_may_hold` around a hoisted operation that is not a call. The runtime holds a failure and returns a placeholder only while that byte is set and the call came from the catalog; anywhere else it stops as before, so an operation the expansion could not hoist never runs on with a placeholder. Test: `a_decimal_or_time_failure_inside_a_library_returns_a_runtime_error`.
- [x] LF-3c, text and currency (2026-12-08): a `split` by an empty separator, `chunks` smaller than one character and a `format_currency` amount that would need rounding hold in a library, the first two counted by the plan as able to fail and hoisted, the last already hoisted as a Decimal method; each runtime entry point holds through the same `corvid_runtime_may_hold` test (`hold_runtime_error`) and returns a value nobody reads (an empty list or String). Found on the way: `chunks` below 1 aborted the program as if it were a compiler bug; it is bad input, and now stops a binary as the runtime error it is. Regex entry points still abort, since the checker validated every pattern and a failure there is a compiler bug. A byte string's length past the Int range holds too, though no real input reaches it. Test: `a_text_or_currency_failure_inside_a_library_returns_a_runtime_error`.
- [x] LF-3c, refinements at record construction (2026-12-08): a record or variant built with a value outside its field's `where` refinement holds in a library. The plan counts the construction of a type with a refined field as able to fail and the expansion hoists it. The construction takes the one-shot "this is checked" mark before lowering its arguments, so only the hoisted construction's own checks may hold, and each sets `corvid_runtime_may_hold` only around its handler call: an argument that runs a lambda never runs with the byte set. In a library the checks call `corvid_refinement_hold_int` and `_text`, which hold the interpreter's message, and otherwise call the stopping handlers, so a binary prints as before. Test: `a_record_outside_its_refinement_inside_a_library_returns_a_runtime_error`.
- [x] LF-3c, assignments (2026-12-08): an assignment that fails holds in a library: integer overflow or division by zero in a compound assignment (to a local, a field, a list item or a map entry), a list index out of bounds, a compound assignment to a map key the map lacks, and a value outside a field's `where` refinement. One question, `OutagePlan::assignment_can_fail`, decides both that the expansion tests the slot after the statement (as after an `approve`) and that lowering holds the failure, so the two cannot disagree; an agent with such an assignment counts as able to fail. A held list write goes to a stand-in slot and a heap item stored there is released; a held map write leaves the map as it was, since aliases see each update, and releases the key. The C map handler asks the runtime (`corvid_library_hold_missing_key`) before it stops. Test: `an_assignment_that_fails_inside_a_library_returns_a_runtime_error`.
- [x] LF-3c, refined parameters (2026-12-08): a call with an argument outside its parameter's `where` refinement holds in a library, whether the host or Corvid code in the library made it. `OutagePlan::checks_parameters_on_entry` answers for all three passes: the plan counts such an agent as able to fail, the expansion makes a slot test the body's first statement, so the failure unwinds by an ordinary return that releases the parameters, and lowering holds the entry check. Test: `a_parameter_outside_its_refinement_inside_a_library_returns_a_runtime_error`.
- [ ] LF-3c, the rest. Still trapping in a library: the runtime's stops in tensors and model calls through `runtime_trap`, and a tool or prompt argument outside its parameter's refinement (checked at the call site before the call).
- [ ] LF-4. Positions TE-3 cannot unwind from yet (a lambda body, a `match` arm, a guard, `parallel` arms) widen with TE-3's own widening on the roadmap. Until then a failure there still stops the host, and the library reference says so by name.

## LF-3 in detail: a trap inside a library

Written 2026-12-03, after LF-1 returned held failures as statuses. A failure at a runtime call is easy to unwind from, because the call is already a statement boundary the TE-3 expansion tests after. A trap is not: it fires in the middle of an expression, such as `total = price * quantity + shipping`, and the value it would have produced is about to be used.

**The rule: a trappable operation is a call that can fail.** In a library build, the outage plan counts every operation that can trap as something that can fail, exactly as it counts a tool call:
- `Int` `+`, `-`, `*` and unary `-`, which can overflow;
- `/` and `%`, which can divide by zero or overflow;
- a `where` refinement check;
- a `match` with no arm for the value;
- a runtime-owned operation that stops on bad input today (`runtime_trap`: decimal and time arithmetic, scalar parsing).

The expansion hoists each one out of its expression into a `let` of its own, followed by the slot test, as it already hoists a failing call. The trap block, instead of trapping, calls `corvid_fail(kind, message)` with the operation's source text (``integer overflow in `price * quantity` ``) and jumps to the code after the operation. The test after it then unwinds by the ordinary early return, so no value computed from the failed operation is ever used, and every owned value is released by the drops the ownership pass places. A binary is unchanged: its plan does not count these operations, and they trap as today.

**What it costs.** Each checked operation already has a compare-and-branch to its trap block. A library adds one store on the failing path, which never runs on the success path, and one slot test per hoisted operation, which does. LF-3 ships with a benchmark of an arithmetic-heavy agent in a library and in a binary, and the cost goes in the reference. If the tests are measurable, the plan can test once per straight-line run of operations instead of after each, because a held failure only needs to be seen before the first use of a failed value, a branch, a call or a return.

**Positions the expansion cannot unwind from yet:** a lambda body, a `match` arm, a guard, a `parallel` arm (TE-3's own list). A trappable operation there keeps trapping in a library until LF-4 widens those positions with TE-3's widening. The library reference names them.

**Alternatives considered:**
- *Poison and continue.* The trap block holds the failure and produces 0, and the slot is tested only before each effectful call, at loop back-edges and at returns. It needs fewer tests, but a poisoned value can still steer a branch, select a different call or index a list before any test sees it, so the code after an overflow runs on a value nobody wrote. Refused: a failure must stop the computation it happened in.
- *A signal handler for the trap instruction.* Refused for the reasons the proposal gives above (skipped drops, undefined behaviour across Rust frames, a handler installed in someone else's process).

## Not in scope

- WebAssembly, whose host boundary is JavaScript: the same rule in its own slice, since a WebAssembly trap already becomes a catchable JavaScript exception.
- Changing what a native binary does on failure.
- A Corvid-level way to catch a denied approval (`try approve ...`); approvals stay uncatchable by `try`, as on the interpreter.
