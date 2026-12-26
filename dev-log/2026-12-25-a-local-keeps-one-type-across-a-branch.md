# A local keeps one type across a branch

Market-readiness item 483 (filed and done in this pull request), found by the native side while making item 481 native. Wrong results, so it went first.

## The bug

Names live for the whole body, and the checker reads a body once, top to bottom, carrying on with the type of the last binding it read. So `word = 1`, then `if flag: word = "a" + "b"`, then `return word` from a `-> String` agent passed `corvid check`, and with `flag` false `corvid run` returned the `Int` 1. The same held for an `else`, a loop body (the next pass reads the new value typed as the old), a name retyped part way through a loop body before a `break` or `continue`, a match arm's pattern rebinding an outer name, and a read after a `match` whose arms bound one name to two types. A build refused these shapes with the native side's own guard.

## What changed

- New rule and error `E0271` (`TypeErrorKind::LocalChangesTypeInBlock`): inside an `if`, `else`, `for` or `while` body or a match arm, a name that already holds a value can only be given a value of the same type. Straight-line rebinding to another type stays allowed.
- A name a match pattern binds that held nothing before the `match` belongs to the arms: each arm has its own and the arms are not compared, so `Ok(v) -> v.length()` beside `Err(v) -> v` checks. Reading such a name outside the arms that bind it (after the `match`, or in an arm reached through an earlier arm's failed guard) where the arms gave it different types is refused with the new `E0272` (`TypeErrorKind::LocalTypeDependsOnArm`). A later `match` may bind it afresh; an `=` outside every block settles it. The first version of this pull request refused the two arms themselves, a correct and common shape; the coordinator caught it before merge.
- `crates/corvid-types/src/checker/branch_bindings.rs` (new): the stack of blocks around the code being checked and `bind_local`, the one function every `=` binding (`stmt.rs`) and every pattern binding (`match_check.rs`) now records a name's type through, and `read_local`, which every read of a local goes through (`expr.rs`, `call.rs`). It compares against `local_types`, the checker's one record; no second scope model.
- `Type::holds_the_same_values_as` (`types.rs`): each type assignable to the other, so `[]` may grow into a `List<Int>` but `Int`/`Float`, `String`/`Grounded<String>`, tainted/trusted and pure/effectful functions are kept apart.
- `stmt.rs`: the `if`, `else`, `for` and `while` bodies are checked through `check_block_inside`; `match_check.rs` pushes a match arm around its pattern, guard and value.
- `docs/reference/errors.md` regenerated; a comment in `docs/reference/grammar.md` states the rule beside the binding production.
- Proposal `docs/proposals/a-local-keeps-one-type-across-a-branch.md`, release note `docs/releases/next-a-local-keeps-one-type-across-a-branch.md`, learnings entry of the same name.

## Decisions

- **Refuse at the binding, not at a later read.** A flow-sensitive join was considered: it accepts a few more programs (retype then return at once), but its error lands on a read far from the cause, and loops need a fixed point over every way into and out of the body, a second control-flow model beside `local_types`. Recorded in the proposal.
- **Names keep their whole-body lifetime.** Giving each block its own names would change what correct programs compute (`result` set in both branches and read after), a change of meaning under the stability page.
- **"The same type" is mutual assignability**, not equality, so `Unknown` parts (from `[]`, `None`, or an earlier error) do not cause a refusal or a cascade. A refused binding still records the new type, as the author meant, so the code after it reports no second error for the one fault.
- **`atomic:`, `try ... else`, lambdas need nothing**: an `atomic:` body is straight line (only a `?` leaves it, and that leaves the agent); `try ... else` and lambdas are expressions whose names are their own.

## Found

- No program in `examples/`, `tests/corpus`, `std`, `crates/corvid-codegen-cl/tests` or `crates/corvid-repl` is newly refused: `corvid check` with the new rule over all 246 `.cor` files there reports no `E0271` or `E0272`.
- Programs written inside Rust tests (the driver, the VM, native parity tests) were not all run locally; the full CI run covers them.
- `native_ability::tests::a_lambda_bound_without_a_type_is_refused_saying_what_to_write` in `corvid-driver` fails locally with and without this change, so it is not caused by it; the build target is shared with other worktrees, and #1363 changes that area.

## Tested

- `cargo test -p corvid-types --lib`: 731 passed, including 9 new tests in `src/tests/branch_bindings.rs`: the `if`, `else`, nested `if`, `for` and `while`, a loop with `break`, a match arm rebinding an outer name; two arms binding one new name to two types and a later `match` rebinding it (both check); that name read after the `match` (refused, `E0272`), settled by `=` after it, and read after arms that agree (both check); and the correct programs: same type in both branches, straight-line rebinding, a new name in the branch, a list growing from `[]`, a name set in both branches and read after. The two-arm test was refused by the first version of this change (its test asserted the refusal).
- `cargo test -p corvid-cli --test a_local_keeps_one_type_across_a_branch`: 3 passed; with the checker change removed, the two refusal tests failed (`corvid check` passed the programs) and the third passed.
- `cargo test -p corvid-driver --lib error_reference`: 6 passed after regenerating `docs/reference/errors.md` with `CORVID_UPDATE_SNAPSHOTS=1`.
- `corvid verify --corpus tests/corpus`: exit 1, from the deliberate `should_fail/tier_disagree.cor` only.
- `cargo test -p corvid-driver --lib`: 304 passed, 1 failed (the test named above, which fails without this change too). The `corvid-vm` and `corvid-repl` library tests in the same command did not report, so they count as not run.

## Not tested

- The checker tests were not seen failing before the change: they name the new error kind, so they do not compile without it. The CLI test was seen failing.
- Native parity tests, the `corvid-vm` and `corvid-repl` library tests, and the driver and CLI integration suites were not run locally; CI runs them under `full-ci`.
- The build target is shared with other worktrees, which rebuild the `corvid` binary under a running test: one later run of the CLI test failed while another worktree's binary stood in its place (that binary passed the program, as `main` does). A run with no other build in flight passed all three.
