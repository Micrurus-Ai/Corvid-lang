# A prompt's imported return type is asked for as the type it is

Market-readiness item 665, found by an outside tester (filed in #1468).

## What was there

With `[models] answers = "recorded"`, a prompt asked something nobody recorded prints the line to add to the answers file, with a placeholder answer. For a choice declared in the same file it printed `"answer":"Fiction"` and named the options. For the same choice brought in with `import "./kinds" use Genre` it printed `"answer":{}` and "a placeholder (empty text, zero, or the first of each choice)". Pasting that line, as the message says to, gave `unusable reply: prompt `classify`: at `variant`: expected one of Fiction, Poetry, found no value (the field is missing)`.

## The cause

The placeholder is built from the schema the prompt's reply is requested with, and that schema was wrong, not the placeholder. `corvid_prompt_format::schema_for` matched `Type::Struct(id)` and looked the declaration up, and had a separate arm, `Type::ImportedStruct(_) => {"type": "object"}`, with a test named `imported_struct_falls_back_to_permissive_object` whose comment said the fields were not available at that point. They are: lowering gives an imported type an id in the same merged table (`remap_struct_type` in `corvid-ir/src/lower.rs`), and the decoder that reads the reply already looked it up there (`corvid-public-json/src/decode.rs`). So the reader knew the type and the writer of the schema did not.

The line to paste was the visible symptom. The same schema is what a live model is sent, so:

- a model asked for an imported choice or record was shown "an object" and none of its options or fields, on every provider, and had to guess the shape;
- a function a prompt is given to call was described to the model the same way where a parameter has an imported type (`corvid-vm/src/interp/prompt/tools.rs` builds it with `schema_for`);
- a local GGUF model's answer was not held to the type (`corvid-driver/src/pipeline/local_prompts.rs`);
- the C header's "JSON shape" comment for an imported type said `{"type": "object"}`;
- the cost a prompt can reach counted the schema as 17 bytes (`CostContract::count_reply_schemas`), so the bound for such a prompt was understated and a `@budget` could pass on the undercount.

Every shape was affected, not only `use Genre`: `use Genre as Kind`, `kinds.Genre` through a module alias, `Option<Genre>`, a record of the importing file with an imported field, an imported record, an imported choice whose options carry data. A `List<Genre>` printed `[]`, which is accepted, though the model was still shown a list of "objects".

## What changed

- `corvid_ir::declared_type` and `declared_type_id` (new file `crates/corvid-ir/src/declared_type.rs`): the declaration a type names, whichever file declared it. `schema_for` and the `Partial<T>` schema use it, so a type from another file is described exactly as one of the file's own. Only a type the table does not hold is still an object of any shape.
- The notice has one producer, `missing_answer` in `crates/corvid-runtime/src/llm/recorded.rs`; `corvid run`, the server's log and `corvid act` print its text. Nothing in it changed: with the right schema it writes the right line.
- Replay (`crates/corvid-runtime/src/replay/reply_type.rs`): a model call records the schema it was asked with, and replay stops when the live schema differs. A trace written before this change recorded `{"type": "object"}` where an imported type stood. `matches` now reads that as "a declared record or choice in this place", so such a trace replays as it did. Without this every earlier trace of a prompt returning an imported type would stop with "its return type changed since the recording".

## Decisions

- **Fix the schema, not the placeholder.** Teaching `answer_template` about imported types would have needed the declarations in the runtime's adapter and left the model's request wrong.
- **One lookup, in the IR crate.** The id of an imported type is only meaningful after lowering (the checker's id is the module's own), so the helper lives beside the table it indexes and not on `Type`.
- **An earlier trace matches by place, not by shape.** The old schema carries no shape, so the alternatives were to refuse those traces (breaks the stability promise) or to stop comparing schemas whenever one side has such an object anywhere (loses the check for the rest of the type). The rule compares everything else exactly and accepts only a record or a choice where the earlier release wrote its object, optional where it was optional.
- **The cost bound rises to the truth.** It is a change to what a correct program is allowed, so it is named in the learnings entry: a `@budget` that held only on the undercount is refused.

## Found and not fixed here

The same pattern, a `match` on `Type::Struct(id)` with no arm for the imported form, is in other places that read a declaration: `corvid-vm/src/interp/grounding.rs` (a record's `Grounded` fields), `corvid-vm/src/interp/connector_json.rs` (a multipart record, a connector's error type), `corvid-runtime/src/browser_forms.rs`, `refused_form.rs`, `connectors.rs`, `corvid-abi/src/action_status.rs`, and on the native side `corvid-runtime/src/ffi_bridge/{form_exports,typed_json}.rs`. None was probed with a program, so none is changed: each needs its failing test first. Reported for the readiness list with the file list; `declared_type` is the lookup to move them to.

Also seen, in someone else's area and not changed: a built program whose entry agent returns an imported type is refused with "`ImportedStruct` requires the cross-file native layout work tracked separately as the lang-cor-imports-basic driver-integration slice" (`crates/corvid-codegen-cl/src/lowering/entry.rs`), which names the project's own pieces of work to a user.

## Tested

- Before, with a `corvid` built from `main` before this change, on the interpreter: ten programs, one per shape, each run with nothing recorded, the printed line pasted, and run again. Every imported shape but the list printed `{}` where the imported type stood and was refused when pasted; the list printed `[]` and ran; the same-file choice was right.
- After, the same ten programs with a `corvid` built from this branch: each prints a line that, pasted unchanged, makes the next run succeed.
- Both engines, `corvid run --target native` and `--target interp`, on the reported program with `main` returning text: nothing recorded prints the same notice with `"answer":"Fiction"` and "the first of Fiction, Poetry" on both; with the line pasted both print `fiction`. A built program does print the notice when run this way.
- New `crates/corvid-driver/tests/an_imported_return_type_is_asked_for_as_declared.rs`: for nine shapes, the schema equals the one the same declarations give in one file, the notice holds the expected placeholder, and the pasted line answers with the value the one-file program reads; a refused reply names the options in the same words as the one-file program; a trace rewritten as an earlier release wrote it replays; the same program built natively reads the reply and refuses a wrong one by its options.
- New case in `crates/corvid-cli/tests/recorded_answer_template.rs`: the reported program through the real CLI.
- Unit tests: `corvid-ir` `declared_type`, `corvid-prompt-format` (an imported type alone, optional, in a list, in a result and partial, against the same type of the file), `corvid-runtime` `replay::reply_type` (the earlier form matches in each place and nothing else does).
- Results of the runs are in the pull request.

## Not tested

- A live model was not asked: that the request now carries the full schema is shown by the schema, not by a provider's answer.
- The server log and `corvid act` were not run; they print the same error text from the one producer.
- A local GGUF model held to an imported type (`language_model_imports.rs` needs the `local-models` feature) was not run here.
