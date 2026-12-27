# Both engines destructure a record through one typed path

A follow-up to `2026-12-26-a-built-program-destructures-a-record.md` (#1435). That slice gave `IrStmt::Destructure` typed `bindings`, each name with its type and its path of field reads, and native code bound the names from them. The interpreter still bound the names from the untyped `pattern`, through the machinery `match` uses. Two readings of one statement could drift.

## What changed

- `crates/corvid-vm/src/interp/stmt.rs`: the interpreter evaluates the value once, then binds each name from `bindings`, reading each step of the path with `read_field`, the function `value.field` uses. Every read is made before any name is bound. Each name is then bound as `name = value.path` binds it: its name is recorded for the step debugger's view of the scope, and any stream bookkeeping left on that local by an earlier binding is cleared.
- `crates/corvid-ir/src/types.rs`, `lower.rs`: `IrStmt::Destructure` no longer carries `pattern`. Nothing read it but the interpreter and the local-renumbering visitor.
- `crates/corvid-ir/src/local_visit.rs`: the visitor that renumbers locals visited the pattern's locals and not the bindings'. It now visits the bindings. Before this, a pass that renumbered locals before `destructure_lets` would have left the bindings pointing at the old locals; native code runs `destructure_lets` first, so no program was affected.
- `crates/corvid-syntax/src/parser.rs`, `crates/corvid-repl/src/lib.rs`: the REPL took no destructuring statement at all. `Point { x, y } = p` was read as an expression and refused at `=`. It is now parsed as the statement a block reads, and the names it binds are kept for the next turn with the types the checker gave them.
- `docs/proposals/a-built-program-destructures-a-record.md`: step 3 records that this is done.

## Decisions

- **Remove `pattern`.** A grep for every reader of `IrStmt::Destructure` (REPL, formatter, LSP, effects, codegen, the wasm backend, `corvid serve`'s approval walk) found only the interpreter's arm and `local_visit` reading it. The formatter, LSP and effect analysis read the AST, not the IR. Keeping an unread field would invite the next reader to use it.
- **Read each step with `read_field`.** It is the one rule for a field read, including that a field of a grounded record is grounded by the record's sources, with the least confidence of the two. The pattern machinery carried a second copy of that rule (`bound_part`); for a destructuring statement both gave the same sources and confidence, at every depth, so no answer changes.
- **The REPL fix is narrow.** Only a record followed by `=` is routed to the statement parser. Other statements the REPL's first-token check does not take (`x += 1`, `p.x = 1`) still stop with a parse error: routing them too would let a turn assign to a name carried from an earlier turn, which the REPL does not write back, so the change would be lost silently.

## Behaviour

No program's answer changes on the interpreter or in a built program. What a person can see change:

- The REPL takes a destructuring line and keeps its names.
- The step debugger shows a destructured name by its name.
- An error on a destructure that did not check (impossible after checking) now names the missing field (`UnknownField`) in place of "a value matching the destructuring pattern".

## Found and strengthened

- The REPL test `persists_values_across_turns` wrote its program with `\` line continuations, which ate the field lines' indentation, so the `type` never declared. It passed only because it looked for the digit `2`, which the parse error's span `[12..13]` also holds. It now writes each line as its own literal and checks the field's value and that no error was printed.

## Tested

- `cargo test -p corvid-ir -p corvid-vm -p corvid-syntax -p corvid-repl --lib`: 55, 349 (1 ignored), 287 and 41 passed.
- The new REPL test `destructured_names_persist_across_turns` failed before the fix (first at the parse, then, with the parse fixed, with "undefined name `x`") and passes after.
- `cargo test -p corvid-driver --test builtin_methods_e2e destructuring`: 1 passed.
- `cargo test -p corvid-codegen-cl --test parity destructur`: 2 passed (`destructuring_records_matches_the_interpreter`, `destructuring_a_grounded_record_reads_its_fields_grounded_on_both_engines`); they linked and ran in WSL.
- `cargo check -p corvid-codegen-wasm -p corvid-cli -p corvid-lsp`: builds.
- `cargo check --workspace --tests` did not finish cleanly: the shared build cache gave missing-`.rmeta` and `foldhash` errors unrelated to this change, and main's test targets do not compile until #1441 merges. CI's `full-ci` run is the full check.

## Not tested

- The doc comment at the top of `crates/corvid-codegen-cl/tests/parity/destructuring.rs` still says the interpreter binds the pattern as `match` does. That file is in the native session's area and is left for it.
