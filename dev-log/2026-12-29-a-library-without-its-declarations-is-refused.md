# A library without its declarations is refused

Readiness 995, asked for by Desktop before launch, after pc found it. A library's runtime starts at its first call and is built from the declarations the library embeds: its models' prices, `traces:`, rules, tables, model files and Python calls. It installs them by calling the library's own exported `corvid_library_declare`, looked up by name. When the lookup found nothing, the runtime started anyway, without a word. On Windows the function was not exported until #1544. What pc saw in v0.2.7-beta.2 on Windows: a declared model failed with "no LLM adapter registered", and runs were not recorded where `traces:` says. Rules on values still held, and `traces: none` recorded nothing. Desktop's release note covers what those libraries lacked; this one covers the new refusal.

**What changed.** A library whose first call cannot find `corvid_library_declare` refuses the call by name, saying what it would have run without and to build it again with this release. The host reads the refusal as the call's error (`corvid_call_agent` answers its runtime-error status), and the runtime is not started.

**A host that links the library statically.** Such a host calls an agent's own function, which runs `corvid_library_declare` itself before starting the runtime, and has no export table the runtime could look in. Refusing there would have refused calls that work. So the declaring function now ends by calling the runtime's `corvid_library_declared`, and the runtime looks the function up by name only when that has not happened. A call through the catalog (`corvid_call_agent`) starts the runtime before any agent's own function runs, so it is the call that looks up, and the one that refuses.

**Who else reaches it.** Only a library's runtime: a built program, a route runner and a job runner start their runtime in their `main` before anything could get here. Every library the compiler builds defines the function (`ObjectEntry::Library` with registry dispatch, the only way a library is built).

**One source.** Both names, the function the library exports and the one it calls back, are constants in `corvid-abi` (`CORVID_LIBRARY_DECLARE_SYMBOL`, `CORVID_LIBRARY_DECLARED_SYMBOL`), which the compiler and the runtime both read. The runtime had the first name as its own literal.

**Alternatives.** The compiler always exporting the function and the runtime refusing whenever the lookup fails (rejected: it refuses a static host's working calls). The library telling the runtime it has declarations through a separate exported flag (rejected: still a lookup by name, which a static host cannot do).

**The test.** `a_library_without_its_declarations_is_refused` builds a library, then removes the function's name from the library's export table by renaming it in place: on Linux and Windows the whole name, and on macOS the last edge of the name in the export trie, which is what macOS's lookup reads. The library is signed again on macOS. A call through the catalog is then refused by name, twice; a call to the agent's own function answers, and a catalog call after it answers too; an unchanged library answers. Without the runtime's change the first test fails (the call answers `Ok`); without the declared signal the second fails (the agent's own function returns 0, refused).

**Tested (macOS).**
- New: `a_library_without_its_declarations_is_refused` (3) and the runtime's `a_library_without_its_declaring_function_is_refused_by_name`.
- Also passed: corvid-runtime lib 1283, corvid-abi (all), corvid-codegen-cl lib 88, the runtime's `cdylib_catalog` 35 and `trace_record` 7, the driver's `library_tables` 2, and from corvid-cli `a_library_calls_python` 6, `a_built_library_follows_its_answers_line` 1 and `the_runtime_works_on_a_stack_of_its_own` 2.
- `cargo check --workspace --all-targets` is clean, and `scripts/launch_check.py --on-a-pull-request` passes every gate.
- `library_local_models` ran nothing: it needs the `local-models` feature, which was not built.

**Not tested.** Linux and Windows locally; CI runs the test on both, and Windows is where the export went missing. A host that links the library statically is not in a test; the direct-call test holds the same path in a shared library.
