# A module's summary shows what it really does

Market-readiness item 469, found by #1347.

## What was wrong

`build_semantic_summary` (corvid-driver/src/modules.rs) made each module's semantic summary when the module was loaded, before it was type-checked. It called `analyze_effects` with an empty method-call record and no imports, so it missed two kinds of call:

- a call written as a method (`account.drain()`);
- a call into a module this one imports.

#1347 stopped the checker reading the summary for `import ... requires`. Three things still showed or published it: `corvid import-summary`, `corvid audit`, and the package registry (`corvid package publish` signs the summary into the index, `corvid package metadata` renders it, and `corvid add` checks the project's package policy against it and writes it into `Corvid.lock`). A package whose public agent wired money through a method that needed a person and cost $0.50 was published as needing nothing and costing nothing.

## What changed

- `corvid_types::module_agent_effects(module, all_modules, config)` is now the one analysis of what each agent of an imported module reaches. It follows calls by name, calls written as methods (through `ResolvedModule::method_calls`) and calls into further imports. `import ... requires @trust/@budget` (checker/import_call.rs) calls it, and so does the driver's summary.
- `corvid_types::record_imported_method_calls` (checker/imported_methods.rs) checks each module whose method calls are not yet recorded, once each, in import order. It wraps the same code the checker runs on itself, so a caller outside the checker gets the same record.
- The load-time summary is deleted. `ResolvedModule::semantic_summary` is removed, and nothing builds a summary at load. The checker's `requires @deterministic/@replayable` now reads the attributes from the agent's declaration, not from the summary. The driver builds a summary only when asked:
  - `inspect_import_semantics` (`corvid import-summary`, `corvid audit`) records method calls across the loaded graph with the project's `corvid.toml`, then summarises each import.
  - `summarize_module_file` (`corvid audit`'s root) and `summarize_package_source` (publish, metadata, add, verify-registry) check the source once to get its own method calls, load and check its imports, and summarise it as a module.
- Registry signatures: `verify_package_signature` now checks the signature over the summary the index carries, which is the one the publisher signed. It uses the summary made from the source only when the index has none. Everything a consumer decides with (`corvid add`'s policy check, the lock) still uses the summary made from the source.
- Release note: `docs/releases/next-a-module-summary-shows-what-it-really-does.md`.

## Decisions

- **Delete, don't keep two paths.** Nothing needed a summary at load time. The only reader on the load path was the checker's `@deterministic/@replayable` check, and the declarations answer that directly. Checking a module costs the same as it does in `corvid check`. The summary is built only by commands that print or publish it.
- **Packages already published keep verifying.** A summary made before this change can be smaller than one made now. If the signature were checked over the summary made now, every such package would fail `corvid add` with "signature verification failed". It is checked over the signed summary instead. This is no weaker against tampering: an edited index summary still fails the signature. A publisher who signs a summary that says too little gains nothing, because consumers never decide with the index summary. `verify-registry` still compares the index summary with the source and reports a mismatch, which is the honest answer for an index that says too little. ([stability](../docs/stability.md): a summary that contradicts the module is a bug and is fixed. A package policy that now refuses such a package is a new refusal.)
- **Registry summaries read the source alone, with no file and no `corvid.toml`.** Publish, metadata, add and verify must make the same summary, or an index made on the publisher's machine would not verify anywhere else. A summary made with no file and no config is unchanged for a single-file package that calls no method reaching an effect and imports nothing. Such a package keeps exactly the summary it had, byte for byte.
- **Three-tier questions.** Backend: the checker's analysis is now the only answer to "what does this module do". Interface: nothing yet. AI: the summary is what a person or an assistant reads before trusting a package. It now agrees with what the compiler enforces.

## Found

- (Filed in the PR body, unnumbered.) A package's summary is made from its source alone, so a relative import inside the package, or a `corvid://` import of another package, is not followed there. Nothing in the source says where those live when it is read by URL. A pinned `https://` import is followed. Stronger: publish from the package directory with its lock, or have the registry refuse to publish a package with an import its summary cannot follow.

## Tested

In WSL, sharing a cargo target directory with other sessions. A run that collided with another worktree's build was discarded and run again; only the clean runs are counted.

- `cargo check --workspace --tests`: no errors or warnings.
- `cargo test -p corvid-driver --test module_summary_follows_calls`: 5 passed. All 5 failed with the fix reversed (`git apply -R`): the summaries did not say `pay` or `clerk` needs a person or costs $0.50.
- `cargo test -p corvid-driver --test effects_across_modules`: 10 passed.
- `cargo test -p corvid-driver --lib package_registry`: 13 passed, including the new test that a package signed with an older, smaller summary still verifies on `corvid add`.
- `cargo test -p corvid-driver --lib`: 304 passed, 1 failed: `native_ability::tests::a_lambda_bound_without_a_type_is_refused_saying_what_to_write`. That test compiles a single file with no imports and goes through no code this change touches. It most likely failed because another session's lambda work was built into the shared target at the same time, but this was not confirmed on a clean `main`.
- `cargo test -p corvid-types --lib`: 722 passed. `cargo test -p corvid-resolve --lib`: 48 passed. `cargo test -p corvid-browser --lib`: 7 passed.

## Not tested

- The registry test was not run against the code from before the fix.
- `corvid package verify-registry` against a real hosted index; the change there is only in which summary the signature is checked over.
- `corvid verify --corpus tests/corpus`, the full workspace suite (CI runs it), macOS and Windows.
- Native code: the summary is a compile-time report, the same for both engines; no run-time path changed.
