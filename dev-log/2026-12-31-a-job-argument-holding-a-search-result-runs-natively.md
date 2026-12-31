# A job argument holding a search result runs natively

Item 788 of the market-readiness list.

## What was wrong

An agent run as a job whose argument holds a search result below itself, such as `found: List<Ranked<Note>>`, was left out of a job runner built with `corvid build`: the built runner refused the job by name (`NativeUnsupported`). The interpreter reads `[]` and refuses an item at `found[0]`, because a search result has no JSON form. Native code holds a search result as a record of its own, so reading the argument by its native shape would have accepted the item the interpreter refuses.

## What changed

- The decode plan (`corvid_public_json::plan`) carries `Ranked<T>`, so a plan can name a type that holds a search result.
- For each argument holding a form-less type that a plan can carry, the compiler writes the argument's type as a decode plan and the runner calls `corvid_job_argument_by_written_type`. It decodes the argument with the program's own types first, the decoder the interpreter uses (`text_reads_as_its_type`), and refuses at the item's place with the decoder's words before native code reads it.
- A held type no plan carries is still refused by name; filed as 810.

- The check accepts a tensor, as the interpreter's reading of a job's argument does, and refuses a secret or an embedding, as it does. The check of request text still refuses a tensor. Found by review: a record holding a search-result list beside a tensor was refused natively and ran on the interpreter.

## Single source of truth

The check is the same decoder the interpreter runs, reached through the decode plan, not a second walk of the type in native code.

## Tested

- `native_job_runner`'s list case now runs on both engines and compares: `[[]]` succeeds on both, and an item is refused as `PayloadType` at "param `found`: at `[0]`" on both. Before the change it failed: native gave `NativeUnsupported`, the interpreter gave success.
- `native_job_runner` also runs a record holding such a list beside a `Tensor<Float32, [2]>` on both engines: an empty list succeeds on both, and an item is refused at `found[0]` on both. Without the tensor fix the native runner refused the empty case at `values`.
- `corvid-public-json` plan tests, including a new one that a search result reads back and its item is refused at its place.
- Runtime and codegen library tests, `cargo check --workspace --all-targets`, and the launch check.

## Not tested

- Windows and Linux built runners locally; CI runs them.
