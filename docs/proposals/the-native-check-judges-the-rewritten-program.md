# The native check judges the program code generation lowers

**Status:** built, for readiness item 364.

## What is wrong

Before lowering, code generation rewrites a dozen of the language's own types into ordinary records and sum types (`compile_object` in `crates/corvid-codegen-cl/src/lib.rs`). For example, `Failure` and `FailureKind`, `TextChunk`, `Response<Body>`, `Upload<Format>`, `Conflict<Row>`, `Ranked<Row>`, `JsonError`, a model's `Outputs` and `RegexMatch` all become records or sums. Destructuring and `+=` on a `Decimal` become plain statements, and a local bound again with another type gets a name of its own.

The driver's check of what native code can run (`native_ability`) looks at the program before those rewrites. So every rule that both sides ask has two answers per type, chosen by `NativeTypeQuestion::Program` or `NativeTypeQuestion::Lowering`. That covers which types are native values, which are reference counted, which can be matched, and which have a JSON form. `NativeTypeQuestion::Program` appears 24 times in `lowering/runtime/type_query.rs`, twice in `public_json.rs` and 9 times in `native_ability.rs`.

When a rule forgets the earlier form, `corvid build` refuses a program native code would run. A `match` on `FailureKind` and `TextChunk.to_json()` were both refused this way until item 549. Each new rewrite reopens the gap, and only a parity program finds it.

## The design

1. **One function rewrites, for both callers.** `corvid_codegen_cl::rewritten_for_native(ir) -> Result<NativeProgram, CodegenError>` runs the passes `compile_object` runs today, in the same order: imported records through `retyped_locals::rename`. `NativeProgram` holds the rewritten `IrFile` and the facts read before the rewrites, which are the connector specs, the Python calls, the caller parameters and the tables. `compile_object` calls it in place of its inline passes.
2. **The check judges what that function gives.** `native_ability` runs on `NativeProgram`'s file. A refusal from the rewrite itself, such as a local bound again in a way native code cannot hold, becomes the check's refusal with the same words.
3. **The two answers stay for now.** The check no longer needs the `Program` answers, but two other readers still read the program as checked: the built server's route table (`route_runner::runner_routes`) and the job runner's table (`lowering::job_runner::runner_table`). Both run before the rewrite and ask, through `native_json_encodable_type`, whether a `Conflict<Row>` or a `Response` has a JSON form. A first version of this slice removed the `Program` answers, and a built server then refused an action answering `Result<Move, Conflict<Move>>`. So the answers stay until those tables read the rewritten program too, filed as readiness item 422.
4. **What a rewrite hides is read from the program as checked.** Two rules ask about a type the rewrite changes: whether the entry agent takes a `Caller`, and whether a connector operation sends an `Upload`. Both read the checked program, as code generation reads its callers and connector specs before the rewrite.
5. **Messages name a rewritten type by its own name.** Each rewritten record or sum keeps the type's written name (`Response`, `Conflict`, `Failure`, `TextChunk`), without its arguments. A refusal that names one says `Response`, not `Response<String>`. No refusal held by a test names one today; restoring the arguments is filed as readiness item 418.

## Alternatives

- **Keep two answers and test that they agree.** This keeps a second copy and only catches drift after the fact. Rejected under single source of truth.
- **Move the rewrites ahead of type checking.** Every tool that reads the checked program, such as the interpreter, the contract and the language server, would see records where the author wrote `Response`. Rejected.
- **Run the whole of code generation as the check.** This would throw away the check's own refusals, which name a cause and a span. Rejected.

## What stays the same

- **No program's answer changes.** The check only gets more accurate, and a refusal's words stay the same.
- **`corvid run` may send more programs to native code.** It uses the check to choose an engine, and both engines give the same answer, as the parity tests hold.
- **What tier this touches.** Only the build of a program changes, not the interface, the backend or an assistant's actions. The gain is that a refusal can no longer differ from what native code runs.

## Slices

1. Extract `rewritten_for_native` from `compile_object`, with no change in behaviour (a refactor commit).
2. Run the check on its result. This is held by the existing `native_ability` tests, the parity corpus, and a new test. In that test a program matches on `FailureKind`, calls `TextChunk.to_json()` and builds a `Conflict<Row>`; it passes the check.
3. The route and job runner tables read the rewritten program, and each rewritten type has one answer (readiness 422).
