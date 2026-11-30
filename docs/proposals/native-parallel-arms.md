# Native parallel arms: `parallel:` and `parallel for` in compiled code

**Status:** proposed 2026-11-29; NP-1 built 2026-11-29. This is dynamic fan-out's FO-4, widened: a native fan-out needs native parallel arms, and a `parallel:` block needs the same thing, so both are built on one runner. No grammar changes, so frontend review is not needed.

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

The coroutine stacks come from the `corosensei` crate, which switches stacks on x86-64 and AArch64 on Linux, macOS and Windows. It handles guard pages and unwinding across stacks. Each stack is a fixed size, set at build time, with a guard page, so an arm that recurses too deep stops the program loudly rather than corrupting a neighbour.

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
- [ ] NP-2. The coroutine scheduler and the yielding bridge helper in `corvid-runtime`. All the bridge's `block_on` sites move to the one helper. It is tested from Rust, with arms that wait on tools finishing in reverse order, a limit, a failure and cancellation.
- [ ] NP-3. Native `parallel:` blocks: each arm lowered as a closure, `corvid_parallel_run`, outcomes and bindings. Parity tests against the interpreter, plus record and replay through `replay_native`.
- [ ] NP-4. Native `parallel for`: the body as a closure over the item, the limit and its 1-to-256 check, the before-start budget check, and input-ordered results. Parity, record and replay. `NotNativeReason::FanOut` is removed.
- [ ] NP-5. Native `try` around a call inside a `parallel` arm, with the outages the arms gather. Today this runs on the interpreter, refused by name; see the recoverable-failures item in the backend roadmap.

## Non-scope

- Arms that compute in parallel on several cores. That needs a thread-safe heap and is not what a fan-out waits on. It is filed as planned work if a real program needs it.
- WebAssembly. A browser has no stack switching without a newer proposal, so it keeps refusing by name.
