### A host that calls an exported symbol directly reads a failure with `corvid_last_failure` (LF-2c), and a refused approval stops a direct call

**The ABI.** A host that calls through `corvid_call_agent` reads a failure as the call's status. A host that calls an exported agent's symbol directly gets only the return value, so a failure inside used to stop the program. Now:
- **The failed call:** returns zero bits, which is a null pointer for a `String`.
- **Reading why:** `int corvid_last_failure(CorvidCallStatus* status, char** message)` returns 1 with the status `corvid_call_agent` would have returned and the message (released with `corvid_free_result`), or 0. Reading it clears it.
- **Latest call only:** each outermost direct call starts with no failure recorded, so the answer is always about the latest call on that thread, as `errno` is.
- **Startup refusals:** a configuration refused at start (LF-2b) is reported the same way, and the agent does not run.

**How:**
- `library_lock` counts the exported wrappers each thread is inside. `in_catalog_call` now means "inside a call the host made", through the catalog or a symbol, so every failure kind that holds for the catalog holds for a direct call.
- `corvid_library_failed`, at the end of the outermost direct call, moves the held failure into `last_failure.rs`'s per-thread record.
- A nested direct call (a host callback that calls back into the library) leaves it held, so the Corvid code around it unwinds.
- The wrapper now reads `corvid_runtime_embed_init_default`'s result and returns zero bits when the start is refused. Its zero-return code is one helper, `emit_zero_return`, shared with the failure path.
- The C header declares `corvid_last_failure`.

**Found: a safety hole since LF-1, shipped in v0.2.0.** LF-1 removed the trap after `approve` in library builds, because a refusal is held and the test after it unwinds. But a direct symbol call was not a catalog call, so nothing was held: the refusal was printed, `corvid_approve_sync` returned false, the slot test passed, and the agent went on to run what the approval guarded. Direct calls now hold the refusal, and the agent stops before the guarded tool. The test proves it by counting that tool's calls. This affects hosts of v0.2.0 libraries that call exported symbols directly. Hosts using `corvid_call_agent` were never affected.

**Proof:** `a_direct_call_that_fails_returns_zero_and_the_host_reads_why`:
- `divide(7, 0)` returns 0, and `corvid_last_failure` gives `RuntimeError` naming the division by zero;
- reading it clears it;
- a later successful call leaves no failure, even after a failed one;
- with a rejecting approver, `shout("hi")` returns null with `ApprovalRequired`, and the guarded tool is called 0 times.

LF-2 is complete; next is LF-4.
