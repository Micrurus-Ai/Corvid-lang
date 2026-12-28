# A built program has the same stack on Windows, and a stopped program says so

Issue #1546. Found while reading the Windows run for #1538: on Windows a built server answered every table write `500 handler_failed`, with `"error":""` in its log, and `corvid run` of a program that writes a table ended with nothing printed. Reads answered. It is in the `windows-command-line` runs 52274309486 (the branch of #1538) and 52286458286 (`main` at `39df1ca39`), and not in the nightly of 2026-12-27 (`a8b053c4d`).

**The cause.** A built server runs each request in a runner, a built program, and logs what the runner wrote to standard error. An empty line and a failed exit means the runner wrote nothing: it was stopped. A built program runs on its main thread and waits there for the runtime's work (`ffi_bridge::waiting`, `handle.block_on`), so the runtime's futures are polled on that thread's stack. Linux and macOS give a main thread 8 MB. Windows takes the size from the program file, and `link.rs` did not ask for one, so it was the linker's 1 MB. A table write, with the runtime the tests build (debug), now needs more than that.

**Reproduced on Linux.** `built_server_live` and `lineage_from_runs`, run with `ulimit -s` set, one run each:

| Main thread's stack | `built_server_live` | `lineage_from_runs` |
| --- | --- | --- |
| 8 MB (the default) | 2 passed | 3 passed |
| 1 MB | 2 failed, `POST /cards` `500`, `"error":""` | 3 failed, `corvid run` printed nothing |
| 2 MB | 2 passed | 3 passed |
| 4 MB | 2 passed | 3 passed |

The same answers and the same empty line as on Windows.

**Which change crossed 1 MB.** A bisect on Linux between the two nightly commits (`a8b053c4d` good, `9d7c4127e` bad, first parents, `lineage_from_runs` with `ulimit -s 1024`, one run a step) ends at `d67f39a3a`, #1512, "A retried job writes its row once": its parent passes, it fails. It did nothing wrong. It put one more function between a write and the database, and the write was already close to the limit.

**What is that large.** Not the futures: a write's future is 21 KB (`table_insert`, measured with `size_of`; 19 KB before #1512). It is the stack frames of the functions that poll them, in the debug build of the runtime the tests link. Read with a debugger at the fault, a built program doing one `Shelf.insert` under a 1 MB stack, at `d67f39a3a`: 24 frames, 1,047,544 bytes, of which

| Frame | Bytes |
| --- | --- |
| `answer_write` (`ffi_bridge/table_exports.rs`) | 254,608 |
| `recorded_table_op` (`runtime/table_replay.rs`) | 250,032 |
| `recorded_table_write` (`runtime/table_replay.rs`), the function #1512 added | 198,768 |
| `within_deadline` (`ffi_bridge/outage.rs`) | 67,072 |
| `wait` (`ffi_bridge/arm_scheduler.rs`) | 65,952 |
| `table_write` and `table_insert` (`tables/recorded.rs`), about 45 KB each | 90,560 |
| the block in `table_exports::table_write` | 44,528 |

Three functions hold a quarter of a megabyte each. A debug build gives every temporary in a function its own place in the frame, and each of these builds several futures and JSON values, one set for each way the write can run (live, replayed, in a job, in a job's own transaction), of which one is used. A release build was not measured. Making those three frames smaller (`answer_write`, `recorded_table_op` and `recorded_table_write`, 200 to 250 KB each in a debug build) is readiness item 913, and is not done here. The fault is older than #1512: a built program's stack was whatever the platform gave, and nothing measured what a write needs.

**Decisions.**

- *Which stack.* The 8 MB that Linux and macOS give, as one named constant (`MAIN_STACK_BYTES`), asked for in the Windows link: `/STACK:8388608` for Microsoft's linker, `-Wl,--stack,8388608` for GNU's. Windows reserves the address space and commits pages as they are used, so a program that needs little uses little. The other choice was to make a write need less stack. That treats one symptom: the next deep path, or a person's own deep recursion, would fail on Windows alone.
- *The link setting is a step, not the design.* It makes Windows equal to the other two platforms' default and no more. It does not cover:
  - a built program on Linux or macOS whose stack limit was lowered: under `ulimit -s 1024` it fails as Windows did;
  - a built library (`--target=cdylib`), which has no main thread of its own: its calls wait on whichever thread of the host called it, with that thread's stack, and no link setting reaches that;
  - a thread the host or the program starts with a smaller stack.

  The design is for native code to wait for the runtime's work on a thread whose stack size Corvid states, on all three systems, so no platform's or host's setting decides whether a write runs. That changes how native code waits (`ffi_bridge::waiting`), the native session's area; it takes it after this lands (readiness item 750). It is not built here.
- *Both Windows linkers.* `link.rs` links with Microsoft's linker or, where the host compiler is GNU's (mingw), with that one; each branch passes the argument in its own spelling, and the test holds both.
- *A stopped program says so.* `corvid_runtime::process_end` turns an exit status into words: a signal on Linux and macOS, an error status of Windows' own (`0xC0000000` to `0xCFFFFFFF`) on Windows. `corvid run` prints `error: ` and the words after a native program that was stopped. A built server's failure line is what the runner wrote, or, when it wrote nothing, how it ended, and is never empty. The built server is its own crate with no `corvid-runtime` beside it, so the module's text is written into it at build time, as `route_path` and `asset_cache` are: one text, two users.
- A code the program chose (`exit(1)`, even `exit(-1)`) is never called a Windows status.

**Sorting the tests that failed on `main` on Windows** (run 52286458286, two of four shards' logs; and 52274309486):

| Cause | Tests |
| --- | --- |
| A built program printed `\r\n` (fixed by #1538) | `a_function_calling_prompt_runs_alike_on_both_engines` (3), `a_generated_mcp_module_runs_alike_on_both_tiers`, `a_program_that_fans_a_stream_out_builds`, `a_served_action_reaches_its_mcp_servers`, `config_location`, `a_rule_is_asked_alike_on_both_engines`, `a_fallback_says_so_alike_on_the_interpreter_and_in_native_code` |
| The stack ran out at a table write (this change) | `built_server_tables` (2), `built_server_live` (2), `built_server_undo`, `lineage_from_runs` (3), `reading_club`, `readme_example_runs`, `several_approvals_in_one_request`, `each_approval_step_names_who_may_decide_it` (2), `an_approval_does_what_comes_before_it_once` (6), `a_path_reaches_the_same_route_on_both_servers`, `a_rule_is_asked_alike_on_both_servers`, `undoing_a_delete_on_a_numbered_table`, the starter board's test |
| The test looked for `answers/` in a path Windows writes `answers\` (fixed here, in the test) | `a_built_servers_log_says_a_fallback_answered_as_corvid_serve_does` |
| A built library does not export `corvid_last_failure` on Windows (its own change) | `a_library_calls_python` (2) |

The second row is what the logs show (a `500` with the empty line, or a silent `corvid run`); that each is the stack is shown by the Windows run on this branch, not by reading.

**Tests.** `process_end`'s own (the empty line of #1546, a code the program chose, a program really killed); `link::tests::a_program_built_on_windows_asks_for_the_stack_other_platforms_give`; `a_program_the_system_stops_says_so`, a correct program that nests 9,000 calls deep with 200 numbers kept across each, which `corvid run` must end with a line that says the stack ran out.

**A mistake of mine in that test, found by CI.** Its first form assumed no machine gives a main thread the stack that program needs. Measured afterwards on Linux, the program is stopped with 12 MB and runs to its end with 16 MB; a developer's shell gives 8 MB, and the Linux CI runner gave enough, so there the program finished and the test failed (run 52327801047). The test now bounds the stack itself: on Linux and macOS it starts `corvid` through a shell that sets the limit to 8 MB, prints the limit that took, and the test fails if it is not at most 8 MB; on Windows the 8 MB is in the built program by its link, the same on every machine. Run on Linux started under limits of 2 MB, 8 MB, 32 MB and unlimited, it passes each time.
