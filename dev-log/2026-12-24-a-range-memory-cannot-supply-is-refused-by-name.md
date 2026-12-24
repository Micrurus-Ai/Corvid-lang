# A range memory cannot supply is refused by name

Slice 2 of `docs/proposals/a-range-too-large-is-refused-before-it-is-built.md`. Backend and AI roadmap: "A range a list can hold but memory cannot supply stops without naming the range".

## What changed

- `corvid_runtime::list_size::range_out_of_memory(start, end)` is the one sentence both engines give:
  `` there is not enough memory to build `range(0, 1000000000000000000)`, a list of 1000000000000000000 numbers ``
- **The interpreter**'s `RangeIntList` arm reserves the list with `Vec::try_reserve_exact`. A refused reservation is an error at the call carrying that sentence. Before, the process aborted with Rust's "memory allocation failed". Desktop agreed that this pull request edits the arm, as it did for slice 1.
- **The C runtime**:
  - `corvid_try_alloc_typed` answers NULL where the system refuses memory. `corvid_alloc_typed` is now that function plus the old exit, so every other caller behaves as before.
  - `corvid_list_range` takes the line, allocates through the fallible version, and on NULL calls the Rust export `corvid_range_out_of_memory(start, end, line)`. That export stops through `stop_program` with the sentence and the line, so a built server ends the run's record and charges it. Before, the program exited with "corvid: out of memory (requested N bytes)" and skipped the record.
- The code generator passes the line to `corvid_list_range`.

## The decision

- The proposal had the native half wait for the allocator item ("The C runtime's allocator still ends a built server's run without ending its record"). That item is about memory that has really run out, where writing a sentence may itself fail. This path does not need it. It knows what it was building and asks fallibly, and the request is refused whole, so the memory the program already had is still there to write the sentence. The allocator item stays open for every other allocation.
- Desktop raised Linux's overcommit before this was built: a huge request can be granted and the process killed later, when the pages are filled. The test therefore uses `range(0, 10^18)`. That is 8 × 10^18 bytes natively, and past `isize::MAX` bytes in the interpreter, so it is beyond what any machine can address and is refused when it is asked for, on every system. A range that fits the address space but not the machine may still be granted and then ended by the operating system with no sentence. The proposal, the roadmap item and the learnings entry say so. The `for` loop slice removes it for a loop.

## Tested

- `native_run_time_errors::a_range_memory_cannot_supply_is_refused_alike_on_both_engines` runs `range(0, 10^18)` on the interpreter and as a built binary. Both stop with the same sentence, and the built program adds `at line 3`. With the engines' changes set aside and only the sentence and the test kept, it failed.
- The whole of `native_run_time_errors` (3) passes, and so do `list_size`'s tests (4), the `range` parity tests in `corvid-codegen-cl` (8), `builtin_methods_e2e` and `while_loop_e2e`. The library tests of `corvid-vm` (340) and `corvid-codegen-cl` (75) pass, and `cargo check --workspace --all-targets` is clean.

## Not tested

- A range that fits the address space but not the machine's memory. On Linux it depends on overcommit, and on any machine it would really fill memory, so no test asks for one.
- A built server's record for this stop is not checked by its own test. It goes through `stop_program`, which `an_actions_stream_is_sent_alike_on_both_servers` holds for a C runtime stop.
