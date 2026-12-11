### A command whose reader has gone ends quietly

**Why.** Market readiness item 76, found by the second dry run. `corvid migrate up | head -1` ended with "failed printing to stdout: Broken pipe" and "error: corvid CLI worker thread panicked". `head` had closed the pipe after its one line, the next `println!` failed, and a print that cannot print panics. It looks like a crash in a tool people are deciding whether to trust, on one of the most ordinary things done with a command line.

**What changed.** A panic hook, installed at start, ends the process with status 141 when the panic is a print failing because its reader closed the pipe, on the thread the command runs on. Every other panic is reported as before.

**Decisions.**
- *Catch the failed print; do not turn the signal back on.* A C program is ended by `SIGPIPE`, which Rust ignores. Restoring it would also end `corvid serve` whenever a client hung up in the middle of a response.
- *Only the command's own thread.* A one-shot command prints from it. A server's request handlers print from other threads, and a server must not stop because whatever collected its log went away; that case is unchanged.
- *Only a reader that left.* "Broken pipe" on Unix and the two Windows pipe errors are matched. A print that failed for another reason, such as a full disk behind a redirect, is a real error and still reported.
- *141*, the status a shell gives a command ended by a closed pipe, so scripts read it as they read any other tool's.
- *It stops at the print.* What the command was asked to do before printing is done: `corvid migrate up` applies before it reports.

**Proof.** `closed_pipe` runs the real `corvid` with the reading end of its output closed before it prints: `--help`, `migrate status` and `tour --list` end with no panic; `migrate up` ends with no panic and the migration is applied. Run with the hook switched off, both tests fail with the panic; with it on, both pass. `is_closed_pipe` has a unit test for what is and is not matched.

**Not tested, here or in CI.** Windows. The two Windows error numbers are matched from the documented messages, and no CI job runs the command line's tests on Windows, so on Windows this is unproven: if the messages differ, the old panic is what remains. A server whose log reader leaves is unchanged and not tested.
