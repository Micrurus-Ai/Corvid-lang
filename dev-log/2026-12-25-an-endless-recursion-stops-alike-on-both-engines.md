# An endless recursion stops alike on both engines

Readiness item 397, the native half of 314. Desktop's #1299 gave the interpreter its limit.

## What was wrong

On the interpreter, a program's agent calls nest at most 10,000 deep, counted. Past that, the run stops with one sentence.

A built program had no limit. A recursion that never reached its base case ran until the stack ran out, and the binary died of a segmentation fault (exit 139, measured before the change on macOS). In a library, it overflowed the host's stack.

## What changed

- **One limit, one sentence.** `corvid_runtime::call_depth` holds the limit (`NESTED_CALL_LIMIT`, 10,000) and the sentence (`calls_nested_too_deep`). Both engines read them from there; it sits outside `ffi_bridge`, since the interpreter is not native code. corvid-vm now uses them in place of its own constant and wording.
- **The counter.** `ffi_bridge::call_depth` counts per thread, so a built server's requests and a library's host calls each count their own. The count is kept by `corvid_agent_enter` and `corvid_agent_leave`, which every agent the program declares already calls, as it begins and on every way out, for its trace frame. So the count adds no call.
  - An arm or route guard the compiler lifted into an agent of its own has no frame. It is not counted, as the interpreter, which lifts nothing, does not count it.
  - The agent a run begins with (`main`, a route's handler, a job's agent, a library's exported agent) is the first one counted. The interpreter counts it as no call, so native code stops when the count passes the limit plus one.
  - Past that, the program stops through `stop_program`, with `corvid: runtime error: <sentence>` and exit status 1.
- **In a library.** A host's call holds the failure instead of stopping. Every agent the program declares now begins by testing for a held failure (`OutagePlan::tests_on_entry`, the test a refined parameter already had). So the agent unwinds to the host before its body runs, and still leaves through `corvid_agent_leave`, which keeps the count paired.

## Alternatives considered

- **Counting at each call site.** This was built first. It counted the lifted arms too, so its count differed from the interpreter's. It also added two runtime calls per agent call, which doubled the time of a call-heavy program with the debug runtime.
- **Counting only calls into a recursive group of agents.** Cheaper, but the count would differ from the interpreter's by the frames of the non-recursive callers above. A program near the limit would then stop on one engine and not the other.
- **A thread-local the compiled code reads itself.** Cranelift reads a thread-local through a call on Linux and macOS, so it saves little over counting in the frame call that already exists.

## What it costs

Measured on this Mac (Apple silicon), with the release runtime, 5 runs each:

| Program | Without the count | With the count |
| --- | --- | --- |
| `fib(37)` (about 78 million agent calls) | 0.42 to 0.44 s | 0.55 to 0.68 s |

That is about 2.3 ns per agent call: two reads of a thread-local. It matters only to a program that does almost nothing but call. Making it cheaper, for example by passing the depth along with each call, is filed on the readiness list as item 322.

## Tests

- **New: `crates/corvid-cli/tests/an_endless_recursion_stops_alike_on_both_engines.rs`.** It runs on the interpreter and as a built binary, and checks:
  - 10,000 nested calls answer.
  - 10,001 stop with the sentence and exit code 1.
  - A recursion with no base case stops the same way.
- **New: `an_endless_recursion_inside_a_library_returns_a_runtime_error`,** in `cdylib_catalog.rs`. It checks that the host gets `CORVID_CALL_RUNTIME_ERROR` with the sentence, that the next calls answer, and that the deepest call the limit allows still answers.
- **New: a unit test** that the counter rises to the limit and comes back down to zero.
- **Ran and passed:**
  - `corvid-codegen-cl --lib` (77)
  - `cdylib_catalog` (32)
  - `cdylib_emission` (14)
  - `outage_expansion` (4)
  - `parity` (452)
- **Not tested:**
  - Windows and Linux. CI runs these tests there.
  - A built server's worker thread near the limit. Its stack is smaller than the main thread's.
