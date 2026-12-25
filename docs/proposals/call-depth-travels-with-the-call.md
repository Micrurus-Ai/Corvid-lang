# A built program counts its nested calls without a thread-local

Readiness item 322. Since #1310 a built program stops a recursion that never ends at the call the interpreter stops it at (`corvid_runtime::call_depth`, 10,000 nested calls). The count is a thread-local that `corvid_agent_enter` raises and `corvid_agent_leave` lowers, around every agent the program declares.

## The problem

Measured on `fib(37)` (about 78 million calls), as a release build on Apple silicon, 5 runs each on 2026-12-25:

| Build | Time |
| --- | --- |
| Counting (main today) | 0.51 to 0.66 s |
| Same build, the two thread-local accesses removed | 0.35 s every run |

The runtime calls around each agent stay in both builds. So the count's two thread-local accesses cost about 2.5 ns per call, and a program that does little but call is up to 1.9 times slower.

There is a second, quieter weakness. The count is per thread, but the arms of a parallel step interleave on one thread (`docs/proposals/native-agent-nesting.md`, "Alternatives considered"). Their raises and lowers mix, so an arm's depth is not its own.

## The design

**The depth travels with the call.** Every agent a built program declares takes one more argument, before its own: the depth it was called at.

```text
agent walk(n: Int) -> Int:        compiled:  walk(depth, n):
    if n == 0:                                   if depth > LIMIT + 1: stop with the limit
        return 0                                 if n == 0: return 0
    return walk(n - 1) + 1                       return walk(depth + 1, n - 1) + 1
```

1. **A call passes its own depth plus one.** The callee compares it with the limit in its prologue: one compare and one branch, no memory access. Past the limit it calls the runtime's one stop (`call_depth::enter`'s message, held as `fail_limit` where stops are held), exactly as today.
2. **A lifted arm or guard passes the depth unchanged.** The interpreter lifts nothing, so it does not count them (as today).
3. **Where a run begins, the depth is 1:** `main`, a route's handler, a job's agent, a held request's handler. These are the places that call `corvid_agent_enter` first today.
4. **A function value carries the depth too.** The signature of the code behind a value (`lowering/expr/callback.rs::signature`) gains the depth after the closure slot. A named function's wrapper passes it on, and a lambda's lifted agent takes it like any agent.
5. **A library's exported agent reads its depth once.** Its C wrapper (`define_extern_c_wrapper`) takes the depth the thread is at when the host calls, from the runtime: 0 for a host's first call, or the depth of the Corvid code that called back into the host. It passes that plus one. The runtime keeps this per host call, not per agent call. Nested catalog calls count on, as today.
6. **Anywhere the runtime calls compiled code** (a tool's agent, a callback), it calls through the wrapper of point 5, so it reads the depth from the same per-thread value.

`corvid_agent_enter` and `corvid_agent_leave` stay for tracing only. Their thread-local accesses for the depth go away.

## Alternatives considered

- **A thread-local the compiled code reads itself** (Cranelift's `tls_value`). Cranelift 0.116 lowers it on every target we build natively: ELF and Mach-O on both architectures, and COFF on x64. But on macOS each access still calls the thread-local thunk, and on Linux the general-dynamic model calls `__tls_get_addr` unless the linker relaxes it. That saves the runtime call, not the access, which is what the measurement says costs. It also keeps the parallel-arms weakness.
- **Count only the agents that can recurse.** A recursion's helpers nest under it too, and the interpreter counts every agent. So stopping at the same call needs every frame counted. Rejected: not exact.
- **Compare the stack pointer with a bound.** Free at run time, but a byte count is not the interpreter's call count. Rejected: not exact.

## Across the tiers

- **Backend:** the same stop at the same call on both engines, as #1310 made it, now without the cost.
- **Interface and AI:** nothing new. A page or an assistant's call that recurses too deep is answered as it is today.

## Stability

Nothing a program or its data can depend on changes (`docs/stability.md`). The added argument is internal to a built program. A library's C ABI is unchanged, because the depth is added inside its wrapper.

## Before building: what the measurement does not yet say

The measurement was taken on macOS only. There, a Rust `thread_local!` is reached through the Mach-O thread-local lookup call on every access. A static Linux executable reads one at a fixed offset from the thread pointer, at almost no cost. So the 2.5 ns per call may be mostly a macOS cost. The design above touches every agent call and every runtime function that can call back into compiled code:

- prompts with tools;
- rule entries called while decoding;
- a library's host calls, where the depth must be republished before the call or recursion through the host goes deeper than today.

It is worth that reach only if the cost holds where most built servers run. **The first step is the same `fib(37)` measurement on x86_64 and aarch64 Linux.** If Linux shows no cost, the cheaper fix is on macOS alone: keep the count where one lookup per call serves both enter and leave. Readiness 322 stays open until that measurement is in.

## Slices

1. Agents and direct calls, lifted arms, entry points, plus the per-thread value for library wrappers. Measure `fib(37)` again.
2. Function values: the callback signature, named-function wrappers and lambdas.
3. Parallel arms: each arm starts from its step's depth, and a test that an arm recursing too deep stops alike on both engines.

Slices 1 and 2 land together if 1 cannot build programs with function values on its own.

## Held by

- `an_endless_recursion_stops_alike_on_both_engines`, unchanged: 10,000 nested calls answer, the 10,001st stops, on both engines.
- `a_row_that_cannot_be_shown_is_marked_alike_on_both_engines` case 4: the limit reached in a row stops the run.
- New cases: recursion through a function value; recursion through a library's host callback (cdylib catalog); an arm of a parallel step.
- `fib(37)` measured before and after, 5 runs each, reported in the dev-log.
