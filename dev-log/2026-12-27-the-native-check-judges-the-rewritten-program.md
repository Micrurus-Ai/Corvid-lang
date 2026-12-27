# The native check judges the rewritten program (readiness 364)

**What changed.** Code generation rewrites the language's own types (`Failure`, `Response`, `Conflict`, `TextChunk` and more) into ordinary records and sum types before lowering. Those passes are now one function, `corvid_codegen_cl::rewrite_types`. Code generation (through `rewritten_for_native`) and the driver's `native_ability` check both call it. The check now judges the program lowering sees. Before, a rule that forgot a type's earlier form made `corvid build` refuse what native code runs.

**Decisions.**
- Two rules still read the program as checked, because the rewrite hides what they ask: whether the entry agent takes a `Caller`, and whether a connector operation sends an `Upload`. Code generation reads its callers and connector specs before the rewrite in the same way.
- A model call whose answer is a model's `Outputs` is recognised as a record call, since `Outputs` is the one model answer that becomes a record.
- The type rules keep their two answers (`NativeTypeQuestion`). The first push removed the `Program` answers for rewritten types. CI then showed the built server's route table and the job runner's table also read the program before the rewrite: a built server refused an action answering `Result<Move, Conflict<Move>>` (`native_routes::a_built_server_runs_an_action_and_records_it_as_corvid_serve_does`). The answers are back, and moving those tables to the rewritten program is filed as 422.
- Refusals name a rewritten type by its record's name, which is the type's own name without its arguments. Filed as 418.

**Found and filed.** Desktop's architecture review found five places where a built server differs from `corvid serve`, plus the hand-counted runtime declarations and the native map's linear scan. Filed as readiness items 404 to 416.

**Tested.**
- `corvid-driver` and `corvid-codegen-cl` with `--no-fail-fast`: 235 test files passed. Two failed, `replay_differential` and `replay_mutation`, because they run `cargo build -p corvid-runtime`, which fails on `main` until #1451 (E0433 in `python_host_exports.rs`). This change does not cause them.
- New test `an_operation_that_sends_an_upload_stays_on_the_interpreter`, shown failing when the checked-program read is removed.
- The `model_outputs` tests (with `local-models` on) fail when the model-call rule is removed and pass with it.
- `text_chunks` now holds that a program that cuts text passes the check.
- `native_routes::a_built_server_runs_an_action_and_records_it_as_corvid_serve_does` fails without the restored answers and passes with them.
- `corvid verify --corpus tests/corpus` exits 1 only on `should_fail/tier_disagree.cor`.

**Not tested.** The command line's parity suite was not run locally; CI runs it. No learnings entry: no program's answer and no message a user reads changes.
