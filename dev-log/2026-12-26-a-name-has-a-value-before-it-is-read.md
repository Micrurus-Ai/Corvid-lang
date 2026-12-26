# A name has a value before it is read

Found on 2026-12-26 while building #1394; not yet on the readiness list. It went ahead of the list's order because it stops a run on some inputs and gave a wrong answer from a build.

## The bug

Nothing checked that a local has a value before it is read. `if flag: x = 7` then `return x` passed `corvid check`. Measured with a binary built from `origin/main` (167edcd94) on 2026-12-26, one run each:

| Program | `corvid run --target=interpreter` | `corvid build`, then the binary |
| --- | --- | --- |
| `if flag: x = 7` / `return x` (`Int`), called with `false` | stopped: "local binding #1 is unbound" | built; printed `0`, exit 0 |
| the same with `x = "seven"` (`String`) | stopped, the same | built; printed an empty line, exit 0 |
| a `for` loop's name read after a loop over an empty list (`return total + last`) | stopped: "local binding #3 is unbound" | built; printed `0`, exit 0 |
| `Ok(v) -> 1`, `Err(_) -> 0`, then `return v + n` | stopped at `v` | refused: "cranelift error: no variable for local `v` — compiler bug" |

So the built binary gave wrong answers: a value nobody wrote, with a clean exit.

## What changed

- `crates/corvid-types/src/checker/value_before_read.rs` (new): the names that hold a value on every path to the line being checked, and whether the line is reached at all. Paths part and meet at the points the checker's walk already has: `stmt.rs` (`if`, `else`, `for`, `while`, `while true`, `return`, `break`, `continue`, a `parallel:` arm, a lambda that waits for its calls), `match_check.rs` (each arm starts from the state after the scrutinee; after the `match`, what every arm bound), `ops.rs` (the right side of `and`/`or`, `try ... else`), `expr.rs` (a lambda's body, a `parallel for` body, a `replay`).
- `branch_bindings.rs`: `bind_local` marks the name as having a value, and `read_local` refuses a read some path left empty with the new `E0275` (`TypeErrorKind::LocalMayHaveNoValue`), naming the variable, pointing at the read and saying which path left it empty. One error per name per path: the reads after it are the same fault.
- `struct_literal_check.rs`: a shorthand field (`Point { x }`) reads through `read_local`, so it is held to every rule a read is (this rule, and `E0272`/`E0273`, which it skipped before).
- `stmt.rs`: `check_block_then`, so a test's or eval's assertions are checked as the body's last lines and see the names it bound.
- `tests/branch_bindings.rs`: one accepted program read a name after a `for` loop that may run zero times; it is now a `while true` loop, keeping what the test holds (this file is also edited by #1394).
- Error reference regenerated; grammar comment, proposal, release note, learnings entry.

## Decisions

- **In the checker's one walk, not a second pass.** The checker already decides where paths part; a separate pass over the tree would be a second copy of those decisions.
- **Only names the body binds itself are tracked.** A name is tracked when a statement or pattern gives it its first type; parameters, route values, lambda parameters and `try ... else failure` names hold a value from the start and are never refused.
- **A later arm reading an earlier arm's pattern name is left to `E0274` (#1394)**, which answers it precisely with the pattern matrix; this rule does not report it a second time.
- **`while true` is the one loop known to run.** Any other condition, even a constant one, may be false the first time.

## Tested

Locally in WSL, after merging `origin/main` (with #1394, #1395, #1397):

- `cargo test -p corvid-types --lib`: 786 passed (25 new tests in `tests/value_before_read.rs`, one for each construct accepted and refused, the message and hint, and the hand-off to `E0274`).
- `cargo test -p corvid-vm --lib`: 349 passed, 1 ignored.
- `cargo test -p corvid-repl --lib`: 40 passed (two new: a refusal inside a turn, and a name a skipped `if` would have bound is not kept for a later turn).
- `cargo test -p corvid-driver --test a_name_has_a_value_before_it_is_read`: 4 passed (a `for` loop, a `match`, an imported module, and an accepted program).
- `cargo test -p corvid-driver --lib`: 318 of 319 passed; the one failure (`test_runner::...creates_snapshot_then_detects_diff_and_updates`) is the run setting `CORVID_UPDATE_SNAPSHOTS=1` to regenerate the error reference, which that test reads.
- `corvid verify --corpus tests/corpus`: exit 1, only on `tests/corpus/should_fail/tier_disagree.cor`.
- `corvid check` over every `.cor` file in the repository outside the corpus (324 files: examples, `std`, tours, fixtures): no `E0275`. No example changed.
- By hand with a built `corvid` from this branch: `corvid run --target=interpreter` and `corvid build` both refuse the four programs in the table above with `E0275`.

## Not tested

- The native parity suite (`corvid-codegen-cl` tests) and the full CI matrix: left to the `full-ci` run. Neither engine changes, so the parity of what runs is untouched; the new refusals come before both.
- macOS and Windows.

## Found

- A record's shorthand field (`Point { x }`) read its local without `read_local`, so it skipped `E0272` and `E0273` too. Fixed here.
- The built binary gave wrong answers for these programs (`0`, an empty string) where the interpreter stopped. With the checker refusing them that path is closed, but native code still has no guard of its own against reading a local nothing wrote; worth a debug assertion in lowering. Not filed on the readiness list here (that list is edited in batches).
- Only `while true` is known to run; `while 1 == 1` or a constant condition is treated as able to run zero times.
