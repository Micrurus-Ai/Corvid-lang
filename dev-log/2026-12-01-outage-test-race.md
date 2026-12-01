# 2026-12-01: tests that touch the process-wide outage state run one at a time

**What failed.** Main's CI failed once at `ffi_bridge::parallel_run::tests::a_failed_arm_raises_its_outage_in_the_caller` (commit e9dab9f). It passes locally every time.

**Why.** Native code's outage state is process-wide (`outage.rs`: the catching flag and the pending outage), and tests that touch it take `outage::tests_serial()`. Nine tests ran parallel arms without it:
- four group tests in `parallel_run.rs`;
- five scheduler tests in `arm_scheduler.rs`.

A group swaps each arm's outage slots and holds a cancellation for an arm that never starts. Run on `cargo test`'s threads beside a locked test, either could replace the outage that test expects. Process-per-test runners hide it. Found from main's CI log; the Desktop session, which owns native parallel arms, confirmed the cause and asked for the wider sweep.

**Fix.** Test-only: the nine take the lock. A sweep of `corvid-runtime` for other tests reaching the state found none (the remaining mentions are the `__corvid_outage__` JSON key and a re-export).

**Proof.** The runtime suite passes six runs in a row on threads.
