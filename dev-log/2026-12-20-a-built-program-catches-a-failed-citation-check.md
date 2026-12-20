# A built program catches a failed citation check

Market readiness item 114, the compiled half of [a failed citation check can be caught](../docs/proposals/a-failed-citation-check-can-be-caught.md).

## What was wrong

A prompt that `cites ... strictly` refuses an answer that quotes nothing from its grounded input. Since 2026-12-11 that refusal is an outage of kind `Model` under `corvid run` and `corvid serve`, so `try ... else` takes it. A program built with `corvid build` instead panicked inside the runtime's check, whatever the program wrote around the call. That ended the run with a Rust panic, not Corvid's stop.

## What changed

- The runtime's check, renamed `corvid_citation_check` (it no longer panics), reports the failure through `outage::fail_error` with the same error and the prompt's failure line. A model that is down goes the same way, so it is held where a `try` can take it, held for a library's host, and otherwise stops the program.
- Compiled code reads the check's answer. When the call is one a `try` covers and the answer quotes nothing, the answer is released and the call gives zero bits, as any held outage leaves it, so nothing unwinding holds a live value.

## Tested

- `crates/corvid-codegen-cl/tests/parity/citations.rs`, three programs, each run on the interpreter and as a built binary under the leak detector:
  - a fallback takes an uncited answer;
  - a cited answer is returned and the fallback does not run;
  - without a `try`, both engines stop saying "citation verification failed for prompt `answer`", and the binary does not panic.
  Without the change, the first and third fail (the binary panicked) and the second passes.
- Parity `prompt`, `citations` and `outages` (34), `corvid-codegen-cl` lib (72), `corvid-runtime` lib (866), the `corvid run` test `a_failed_citation_check_can_be_caught` (3), and `cargo check --workspace --all-targets`.

## Not tested

- A compiled library whose host calls an agent with an uncited answer. The runtime holds it for the host, as it holds a model that is down, but no test calls one.
- The interpreter's own program from the proposal, which matches on the `Result` the `try` gives and writes `"answer: " + reply` in an arm. Native code refuses that arm (text joined to grounded text), so the test uses a grounded fallback. Filed on the backend roadmap.
