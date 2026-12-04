### Native builds call local models (NL-2b)

A program that imported a model ran only on the interpreter. Now a native build calls a tensor model with one output that the program's own file imports. [Proposal](../docs/proposals/native-local-models.md).

**Now:**
- **The model registry.** Code generation embeds each model import (alias, path from the source and SHA-256) as JSON built by the runtime's own `native_model_imports_json`. The generated `main` registers it with `corvid_register_local_models`, and the runtime opens every model when it is built (`build_corvid_runtime`). A missing file, or one whose SHA-256 differs from the file compiled against, stops the program before it runs, naming the model and the path.
- **The call.** `corvid_model_call(alias, declared_in, inputs, count)` runs `Runtime::call_model`, the interpreter's path, so the input check, the `model_call` and `model_result` events and replay are one implementation. It runs within any `try ... timeout` deadline.
- **Placement.** `corvid build`, and every native `corvid run`, places each model beside the binary at its path from the source: hard-linked when possible, copied otherwise, and checked by SHA-256 (`build/models_beside.rs`). The run cache is shared, so placement happens before each run, not only at build.
- **`native_ability`** accepts exactly that case, and refuses each other case with its own reason: several outputs (NL-2c), a model imported by another module, a backend chosen in `corvid.toml`, the other model kinds (NL-3, NL-4). Model calls in a library are refused too, because a library's runtime would look beside the host program.

**Decisions:** paths resolve against the binary's directory and never the working directory, so a binary means the same thing wherever it is started. Placement by hard link makes the binary and `models/` folder a bundle without copying gigabytes of weights. The proposal's alternatives are unchanged.

**Found while here:** model calls did not count as runtime use, so a native `main` that only called a model would never have built its runtime or opened its models. They count now.

**Proof:** `a_model_runs_natively_and_its_binary_refuses_another_file` (engines on): the native answer equals the interpreter's `[14.0,26.0]`, and a replaced or removed model stops the binary with its name and path. Also `a_missing_model_is_refused_with_its_path` and `only_the_file_compiled_against_opens`, the model tests with engines (8) and without (3), the native-ability tests (44) and the codegen library tests (62). The trace and replay of a native call share the interpreter's `call_model`; a native-tier replay test of a model call is still to write, filed with NL-2c.
