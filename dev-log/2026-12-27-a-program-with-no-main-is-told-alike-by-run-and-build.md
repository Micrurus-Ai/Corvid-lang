# A program with no `main` is told alike by `corvid run` and `corvid build`

Readiness 701, built on Desktop's #1478, which had already taken calcs and actions out of `IrFile::own_agent_names` and given a plain build of a server program the line `corvid build <file> --target server`.

## What was wrong

- Plain `corvid run` of a program with no entry agent chose native code, so it printed the build's sentence behind "native codegen failed for `shop`:".
- `corvid run --target interp` said "name it with `--agent`". `corvid run` has no such flag. A trial report filed this in June as `35V2-P33-corvid-run-agent-flag`.
- The rule for choosing the entry agent (the only agent, or `main`) was written twice, once in `corvid_codegen_cl::entry_agent` and once in the interpreter's run. The sentence was written three times: in code generation, in `RunError::AmbiguousAgent` and in the build.

## What changed

- `corvid-ir`'s `entry_agent.rs` holds the rule (`IrFile::entry_agent`) and the sentence (`IrFile::no_entry_agent_sentence(source, StartedBy::Run | Build)`). Code generation, the build, the interpreter's run and `corvid run`'s dispatch all ask it.
- `corvid run` checks for an entry agent before it chooses an engine. So the interpreter and native code refuse the program in the same words and exit 1.
- A program a server serves gets the line that serves it (`corvid serve <file>`) or builds it (`corvid build <file> --target server`). Any other program is told to name one of its agents `main`.
- The sentence lives in `corvid-ir`, not in code generation, because it is words a person reads and every engine reaches the IR.

Alternatives considered: adding the `--agent` flag the old message suggested. It was rejected: a built program has no such choice, so the flag would work on one engine only.

## Tested

- `a_program_with_no_main_is_told_alike` (CLI, 2 tests). It runs plain `corvid run`, `--target interp` and `--target native` on a server program and on a program with several agents, and checks the build's sentence. Before the change, plain `corvid run` printed the native build's sentence.
- driver lib 362, including Desktop's three build tests with their words unchanged. codegen lib 80, ir lib 60, `cargo check --workspace --all-targets`.

Not tested: Windows. A build's exit status for this refusal stays 2, the status of a build stopped by a driver error; a type error stops a build with 1. That difference is older than this change and is not changed here.
