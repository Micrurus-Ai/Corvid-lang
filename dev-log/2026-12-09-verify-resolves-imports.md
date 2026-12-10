### `corvid verify --corpus` verifies a project of several modules (market readiness, item 6)

**The bug.** `corvid verify --corpus` reported every program with an import as "incomplete". It also reported an agent's `@budget` as unbounded where `corvid check` accepted it, and printed compile errors as Rust debug structs.

**Cause.** The verifier had its own front end: it lexed, parsed, resolved and checked each file alone, with no path, no imports and no `corvid.toml`, then built its effect registry from the file's own `effect` declarations. It was a second copy of what the driver does, and it had fallen behind.

**Fix.** `Frontend::load` in `crates/corvid-differential-verify/src/lib.rs` calls the driver's `compile_program_at_path`, the pipeline `corvid check`, `run` and `build` use. From its result:

- the effect registry is `effect_registry_for`, the checker's: imported public effects and the dimensions `corvid.toml` declares;
- the static profile is `analyze_effects_with_imports`, which follows a call into another module, so an imported prompt's cost counts toward the agent's `@budget`;
- the prompts and tools a trace can name include those of the imported modules, so the interpreter, native and replay profiles are read from the same declarations;
- a program that does not compile is reported with the compiler's messages and codes, one a line.

**Decision: what is a program.** A corpus directory now holds modules as well as programs. A file that parses and declares no agent is a module: it is checked with each program that imports it and has nothing to run, so it is skipped and never reported as a failure. A file with an agent is verified as before. A file that does not parse is kept, so its error is shown.

**Proof.** In the verifier's tests: `a_project_of_several_modules_is_verified_through_its_imports` (a program and a module with a priced prompt: no failure, one report, no divergence, the imported effect in every tier's profile) and `a_program_that_does_not_compile_is_reported_in_words`. The corpus gate on `tests/corpus` still exits 1 on the deliberate fixtures only.

**Not checked.** A module that declares agents of its own is still verified as a program, and needs one named `main` when it has several. An imported module's *private* effect on a prompt: the run-time profile is composed with the root program's registry.
