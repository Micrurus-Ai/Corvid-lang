# Native parallel arms: `parallel:` and `parallel for` in compiled code

**Status:** proposed 2026-11-29; NP-1, NP-2a, NP-2b and NP-3a built 2026-11-29, NP-3b on 2026-11-30. This is dynamic fan-out's FO-4, widened: a native fan-out needs native parallel arms, and a `parallel:` block needs the same thing, so both are built on one runner. No grammar changes, so frontend review is not needed.

## The problem

A program that uses `parallel:` or `parallel for` runs on the interpreter. `corvid build` refuses it by name, and `corvid run` picks the interpreter. A fan-out over forty documents is exactly the kind of program a team wants to ship as one native binary, and today it cannot be.

Native code cannot simply run the arms on threads. The native heap is single-threaded by design (`runtime/alloc.c`):
- reference counts are not atomic;
- every allocation is linked into one global list, which the collector sweeps.

Making the heap safe across threads would cost every program, including the ones that never run anything at once.

The parallelism a fan-out needs is not parallel computation. It is overlapped waiting. Each item spends almost all its time waiting on a model or a tool. So the arms only need to take turns at the moments they wait.

## The design

The arms run as coroutines on the one native thread, sharing the one heap.

```corvid
agent triage(tickets: List<Ticket>) -> List<Verdict>:
    return parallel for ticket in tickets, at most 8:
        classify(ticket)
```

compiles to:

1. **The body is a closure.** The fan-out's body compiles as a closure `fn(item) -> T` over the locals it reads. This uses the native closure lowering lambdas already use (`lowering/expr/callback.rs`). A `parallel:` arm compiles as a closure with no arguments.
2. **One runtime call runs them.** The closure and the list go to a runtime function, `corvid_parallel_run(closures or list + closure, limit)`. It starts each arm on a coroutine stack of its own, at most `limit` at once.
3. **An arm yields at the moment it waits.** Every native call that waits (a tool, a prompt, an approval, a connector, a sleep) already goes through the FFI bridge's `block_on`. That becomes one helper. On an arm's coroutine, it hands the future to the async runtime and yields to the scheduler. Off an arm, it blocks as it does today, so every program that runs nothing at once is unchanged.
4. **The scheduler resumes whichever arm's call finished.** When every running arm is waiting, it waits for the first call to finish and resumes that arm. Waiting overlaps; computation never does, so the heap is never touched by two arms at once.
5. **The collector needs no change.** It finds its roots by trial deletion, not by walking stacks (`runtime/collector.c`). A suspended arm's locals are held by reference counts like any other.

The coroutine stacks come from the `corosensei` crate. It switches stacks on x86-64 Linux, macOS and Windows, and on AArch64 Linux and macOS, and it handles guard pages and unwinding across stacks. It has no Windows-on-Arm backend. Native code is already refused by name there, because Cranelift cannot write those objects, so the dependency and the scheduler are left out of that target, and of WebAssembly. Each stack is eight megabytes of reserved memory with a guard page, so an arm that recurses too deep stops the program loudly rather than corrupting a neighbour.

**Decided while building NP-2a: what belongs to one arm.** Compiled code reads two things through per-thread slots: the deadlines of the `try ... timeout` it is inside, and the outage it is unwinding. With arms taking turns on one thread, those slots would be shared. An outage unwinding out of one arm would reach that arm's top before any other arm runs, and the next arm to check after a call would then wrongly unwind on it. So each arm owns its slots. The scheduler swaps them in when it resumes the arm and out when the arm suspends or ends. A new arm starts with the deadlines of the code that started it, since a `try ... timeout` around the group bounds every arm, and with no outage. The outage an arm ends with is reported with its value, as that arm's failure.

### Same semantics as the interpreter, from one source

A native fan-out must behave exactly as the interpreter's does: the same failure rule, cancellation, budget, record and replay. Two hand-written copies of these rules would drift. So the rules move out of the VM's `interp/parallel_arms.rs` into `corvid-runtime`, as an arm-group recorder that both tiers drive:
- which arm's failure is the group's;
- when a reversible arm is cancelled, and when an arm past a non-reversible step is shielded;
- the order costs are charged in;
- the `parallel_events` records each arm and the group write.

The VM keeps its futures, and native code uses coroutines. Each calls the same recorder at each arm's start and end and at the join.

- **Trace:** each arm gets its own buffered tracer, flushed in arm order at the join. On resume, the scheduler makes the arm's tracer the current one for bridge calls, so an arm's records land in its own buffer.
- **Replay:** arms run one after another, in arm order, with no coroutines, as the interpreter does. A recorded cancellation stops its arm at the recorded tool call.
- **Budget:** the run-time check before any item starts, then each arm's actual spend charged in arm order at the join.

**Settled before NP-3, from reading the code (2026-11-29):**
- **The calling shape** hands the runtime one entry function per arm and its environment, as the native list helpers hand over a closure and its entry function. It is revised in NP-3c below: a generated function per arm, because native lambdas carry only integers.
- **Each arm's worst case is known at compile time.** The profile walk (`parallel_profile` in `corvid-vm`) moves to a crate the code generator can use, so native code passes each arm's cost and reversibility as constants. The two tiers keep one walk.
- **Each arm writes its own trace buffer.** The bridge holds one runtime and tracer, so the arm's buffered runtime joins its slots and is swapped in while it runs, as its deadlines are. Buffers flush in arm order at the join.
- **Budgets** follow native code's observation path. An agent's entry passes its `@budget` bound to `begin_direct_observation`, and the fan-out's check before it starts is made against what that observation has left.

## Three tiers

- **Backend:** a fan-out ships in the native binary, with the same results, record and replay as the interpreter's.
- **Frontend:** nothing changes for the UI. FO-3b's progress events come from the shared recorder, so they reach the UI from native and interpreted code alike, once they exist.
- **AI:** an assistant calling an action that fans out sees the same lineage either way: one `parallel for` span with a branch per item.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| OS threads with a thread-safe heap (atomic refcounts, a locked or per-thread allocation list) | Costs every program on every retain and release, to speed up waiting that does not need threads. A large rewrite of the runtime's core. |
| OS threads, one heap per arm, values copied in and out | The allocation list and the collector's state are global. The copying doubles the memory for large items and still needs the bridge to know which heap it is in. |
| Compile arms to state machines (async lowering in Cranelift) | Every function an arm calls, transitively, would need a second, resumable form. A coroutine gives the same overlap with no change to how functions compile. |
| Run the arms one after another in native code | Gives the right results but throws away the reason to fan out. A silent slowdown is a degradation, which the "narrowing is temporary" rule forbids: what is not built is refused by name. |

## Slices

- [x] NP-1. Built 2026-11-29: `corvid_runtime::parallel_group`. `ArmGate::before_dispatch` is the check at every tool call. `ArmGroup` schedules, settles, records and finishes. The VM's `run_arms` drives both, its four per-arm fields replaced by one `arm_gate`, with no change in behaviour, proven by the existing parallel, fan-out and replay tests.
- [x] NP-2a. Built 2026-11-29: `ffi_bridge::arm_scheduler`. `run_arms` runs arms as coroutines, at most a limit at once, and stops starting arms once told to. `wait` suspends an arm, or blocks outside one. A nested group waits through `wait` too, so the arms outside keep running. Each arm has its own deadlines and outage. Tests from Rust cover overlapped waits ending in arm order, the limit, stopping, a nested group, and per-arm deadlines and outages.
- [x] NP-2b. Built 2026-11-29. Every wait in native code goes through `ffi_bridge::wait`: `within_deadline` (model calls, typed JSON tools), the approval gate, the no-argument tool call, and the `block_on` in the `#[tool]` wrappers that `corvid-macros` generates. A test fails if a `block_on` appears in the bridge or the macro outside `wait`. `wait` accepts a future that borrows from the arm's frames, as a model call's does. That is sound because the arm stays suspended until its future is answered, and the scheduler drops pending futures before arms.
- [x] NP-3a. Built 2026-11-29: `ffi_bridge::parallel_run::run_group`. It schedules a group through `ArmGroup`. Each arm writes its own trace buffer through a runtime of its own, between its branch records. The buffers flush in arm order, each arm's spend is charged to the code around the group in arm order, and replay runs the arms in order. Per arm, the scheduler also swaps the observation stacks that compiled agents push and pop, which would otherwise interleave, and the arm's gate. The profile walk moved to `corvid_ir::parallel_profile`, so the code generator can read each arm's worst case.
- [x] NP-3b. Built 2026-11-30. The gate at every native tool call, and how a stopped arm unwinds. `corvid_runtime_call` takes the tool's reversibility, which the code generator passes from `IrTool::effect_reversible`, and asks `before_tool_call` before it dispatches. A stopped arm holds a cancellation that `corvid_outage_pending` reports and `corvid_outage_pending_for` does not, and `ArmEnded::cancelled` reports it. Turning holding on in programs with arms, and lowering arm closures with the post-call test, come with NP-3c, which lowers the arms. Settled from reading the code on 2026-11-30:
  - **The check lives in the runtime, once.** Every native tool call is a runtime-owned call (`lower_runtime_call`), linked `#[tool]` implementations included, which the runtime reaches through their registered entry points. So the runtime's tool dispatch asks `arm_scheduler::current_gate()` before it calls, with the tool's reversibility from the embedded plan. No generated code changes for the check itself.
  - **A stopped arm unwinds the way an outage does** (TE-3, `native-recoverable-failures.md`). The runtime holds a cancellation in the arm's own pending slot and returns zero bits. Every caller on the arm's stack returns early, releasing its owned values through the scope-exit drops the ownership pass already places, so reference counts stay exact. There is no `longjmp`, no forced unwind of the coroutine and no leaked stack. The arm's closure returns, and the group reads the held cancellation from the arm's slots as that arm's outcome.
  - **A cancellation is not an outage.** It is held with its own kind, which `corvid_outage_pending` reports, so code keeps unwinding, but which `corvid_outage_pending_for` does not, so no `try` inside the arm takes it. On the interpreter, `ParallelArmCancelled` is not an outage either.
  - **Unwinding is on wherever an arm can reach.** A program with a `parallel:` block or fan-out turns holding on (`corvid_outage_catching`). The functions an arm's closure can reach are lowered with the post-call test that TE-3 emits for code a `try` can reach, from the same call-graph pass, so a cancellation deep in an agent an arm calls unwinds to the arm. The arm's closure is lowered the same way (NP-3c), unlike a lambda a native list helper runs, which still stops the program.
- [x] NP-3c. Native `parallel:` blocks, built 2026-11-30. Revised on 2026-11-30, after reading the code generator:
  - **Not through native lambdas.** `native_callback_type` accepts only `Int` parameters and an `Int` or `Bool` result, so a lambda cannot carry most arms, a model call that returns a record for one.
  - **One generated function per arm instead,** with the uniform signature `fn(env, out)`. The parent stores the locals the arm's call reads in an environment array. The arm function loads them, lowers the arm's call with the ordinary expression lowering, and writes the result's 64 bits to `out` (a float's bits, a pointer for a record), so the runtime needs no calling convention per result type. The arm evaluates its own arguments, as on the interpreter, so their records land in its buffer.
  - **Captured values are borrowed.** The parent keeps them alive until the join, as `callback::create` handles a lambda's captures, widened from `Int` to every native value type.
  - **`corvid_parallel_run(plans, count, arms, envs, results)`** runs the arms through `run_group`. `plans` is a read-only JSON text of each arm's name, worst-case cost and reversibility, from `corvid_ir::parallel_profile` at compile time, parsed once by its address, as decode plans are. Each completed arm's bits go to `results`, and the parent binds them to the arms' names.
  - **A failed group fails in its caller.** The first failed arm's outage is held in the caller's own slot, and the statement is followed by the post-call test, so it unwinds to a `try` or stops the program as any failing call does. A cancelled group, possible only inside another arm, holds a cancellation.
  - **Holding is on in a program with arms.** `OutagePlan::catches` is also true when the program has a `parallel:` block, so the agents an arm calls unwind instead of exiting. They are already the outage plan's fallible agents, with the propagation pass's early returns. A program without arms is unchanged.
  - `native_ability` accepts a `parallel:` block whose arms' calls and result types are native. `ParallelBlock` goes once every arm form lowers.
  - Proof: parity tests against the interpreter for results, failure order, cancellation and the shield, plus record and replay through `replay_native`.
  - **As built:**
    - Each arm is lifted into an agent of its own (`outage_lift::lift_parallel_arms`), which also handles an arm whose arguments fail (`a = f(g(x))`), so that narrowing is not needed.
    - The entry `fn(env, out)` gives the agent each argument as any agent call does: a reference of its own for an owned parameter, none for a borrowed one.
    - Every read in an arm is a borrow in the ownership dataflow, whatever call it sits in.
    - `OutagePlan::catches` is on in a program with arms, and the expansion pass tests the slot after a block whose arms can fail.
    - `native_ability` accepts the block, and the `ParallelBlock` reason is gone.
    - Proof: `tests/parity/parallel.rs` runs agent arms, tool arms sharing a captured `String`, and a failing arm, on both tiers under the leak detector. The leak detector caught the agent-argument case, which read the shared `String` as owned, before the read was made a borrow.
  - [x] Proved 2026-11-30:
    - `compiled_arms_wait_at_once` (parity): two arms each calling the linked `slow_answer(600)` finish under 1.05 s, against 1.2 s in sequence, with no leaks.
    - `a_native_parallel_block_records_and_replays` (replay_native): a block with a tool arm and a prompt arm records its group, replays to the same output, and gives the same trace shape.
  - Built first (2026-11-30): the runtime half. `corvid_parallel_run` parses the group plan once by its address and runs each `fn(env, out)` arm through `run_group`. It writes completed arms' bits, and raises the first failed arm's outage whole (`HeldOutage`, with its deadline) in the caller's slot. Tested from Rust with compiled-style arms. The code generator's half is next.
- [x] NP-4a. Built 2026-11-30: native code stops at an `@budget` at run time, as the interpreter does.
  - **The scopes.** Each call to an agent with a budget opens a budget scope (`corvid_budget_scope_begin` and `_end`), as does a budgeted entry agent in `main`. A call site is where an agent always returns to, an unwinding outage included.
  - **The check.** Model spend is recorded into every scope open, and the first budget passed, outermost first as on the interpreter, stops the program with `budget_exceeded_message`.
  - **Libraries.** A binary's `main` turns stopping on (`corvid_budget_stops`). A library leaves it off, and its host reads each call's observation as before.
  - **Arms.** An arm starts with a view of each budget open around it, so it is held to them as it spends. The join checks again, since arms that each kept within a budget can pass it together.
  - **Found and fixed first:**
    - the interpreter's own budget let a helper's spend through (`@budget` covers the whole call tree);
    - a native arm's model spend went to the scheduler's observations, because usage is recorded while a call's future is polled.
  - **Proof:** `tests/parity/parallel.rs`-style native tests in `tests/parity/budget.rs`: a helper's spend stops a compiled caller with the interpreter's message, an arm's spend counts toward the budget around its block, and a call tree within its budget runs.
  - **Filed:** no model has a price outside tests, so live calls cost $0 and the stop cannot yet trip against a real provider (backend roadmap, item 8).
- [x] NP-4. Built 2026-12-06: native `parallel for`.
  - **The body is an agent.** The lift that makes a `parallel:` arm one call of an agent does the same for a fan-out's body: an agent taking the item and the locals the body reads. So the body's arguments, failures and ownership are an ordinary agent's, and the entry function is the one a `parallel:` arm has.
  - **One entry for every item.** The parent stores the locals in one environment with an empty slot for the item. `corvid_parallel_for` copies it per item, puts the item in its slot, and runs the entry through the group runner a `parallel:` block uses, with at most `limit` at a time. The results are a new list in the items' order.
  - **The checks.** The limit is held to 1 to 256 and, under a budget, the items times one item's exact worst case must fit what is left before any item starts. Both tiers word the two refusals from one place (`parallel_group::fan_out_limit_message`, `fan_out_over_budget_message`).
  - **Failure.** The first failed item's outage is raised in the agent's own slot at the join, the results of the items that finished are released, and the test after the fan-out unwinds, so a `try` around the agent catches it.
  - **Proof:** `tests/parity/fan_out.rs` (order, a body that is any expression, counted items and results, no items, a failing item, a `try` that catches, the limit's reason, runs waiting at once up to the limit; all under the leak detector) and `a_native_fan_out_records_and_replays` (replay_native).
  - **Still refused by name:** a fan-out whose body the lift does not reach. No source form reaches that today (a body is a block, so it cannot sit in a lambda), and `NotNativeReason::FanOut` stays as the name for it rather than a silent wrong build.
- [ ] NP-5. Native `try` around a call inside a `parallel` arm, with the outages the arms gather. Today this runs on the interpreter, refused by name; see the recoverable-failures item in the backend roadmap.

## Non-scope

- Arms that compute in parallel on several cores. That needs a thread-safe heap and is not what a fan-out waits on. It is filed as planned work if a real program needs it.
- WebAssembly. A browser has no stack switching without a newer proposal, so it keeps refusing by name.
