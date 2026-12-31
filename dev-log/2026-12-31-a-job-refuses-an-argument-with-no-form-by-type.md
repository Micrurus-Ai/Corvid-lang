# A job refuses an argument with no JSON form by its type, on both engines

Desktop's native findings, 1572. A job runner built with `corvid build` did not build at all for a program with an agent that takes a search result before its `Caller` (`scored(found: Ranked<Note>, by: Caller)`). With that mended, native code still read a search result as the record it holds one as, where the interpreter refuses it. So a job naming `ranked(found: Ranked<Note>)` ran natively and was refused on the interpreter.

## What changed

- `corvid_public_json::has_json_form(ty)` says whether the decoder has a reading for a type itself, or refuses every value of it. Its match names every `Type`, so a new type cannot fall through unjudged. `decode/json_form_agrees.rs` holds it to the decoder:
  - each type it says has no form is never read and is refused in the decoder's words;
  - each type with a form is read from some JSON and never refused for itself;
  - a list, an option and a record holding a search result each have a form, and are refused only at the item that is there.
- The job runner refuses an argument by type at the first parameter whose declared type has no form. Before, it did so only at a `Caller`. It uses the same refusal and the same words. A grounded value and an embedding are refused in words of their own, which this refusal does not write, so they stay refused by name at build.
- An agent whose argument holds a type with no form below itself (`List<Ranked<Note>>`) is left out of the runner and refused by name, a narrowing filed as readiness 788.
- `encode.rs`'s own list says why it is not `has_json_form`: some types are written and never read.

## Why the type itself, not what it holds

Desktop's reading, which the agreement test confirms: the decoder refuses only when it reaches a value. `[]` for a list of search results decodes, so refusing the whole argument by its type would disagree with the interpreter the other way.

## Why not decode the arguments by the program's own types

That is the strong form, and it is 788. A decode plan cannot carry a `Ranked<Note>`, and the declared types do not reach the runtime, so the runner can read only the rewritten types.

## Tested

On macOS:
- `native_job_runner`: `scored` and `ranked` are refused alike on both engines. For `listed`, the interpreter reads `[]` and refuses `[x]` at `[0]`, and the runner refuses the job by name. Before, the runner read `found` as a record and refused `by`, or ran `ranked`.
- `corvid-public-json`'s library tests (135), with the three agreement tests.
- `corvid-codegen-cl`'s library tests (88), and `cargo check --workspace --all-targets`.

## Not tested

Windows and Linux, which CI runs.
