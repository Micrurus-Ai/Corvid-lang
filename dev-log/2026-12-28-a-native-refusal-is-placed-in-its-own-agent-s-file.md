# A native refusal is placed in its own agent's file

Readiness item 726, filed by Desktop with 623 (#1498).

## What was weak

A native refusal named the agent it was found in by name (`NativeRefusal::agent: Option<String>`, `WrittenIn::Agent(String)`, `RetypedLocal::agent: String`). Placing it asked `IrFile::file_of_agents_named`, which answers "shared" when the root file and a module each declare an agent of that name, and the refusal then gave no line. A refusal in an arm the compiler lifted into an agent of its own was found by parsing the lifted agent's name (`lifted_arm_owner`), and a twice-lifted arm was named by its compiler-made name.

## What changed

- `WrittenIn::Agent` and `RetypedLocal::agent` carry the agent's `DefId`.
- `outage_lift::lift_failing_arms_with_authors` lifts as before and also returns, for each lifted agent, the id of the agent the author wrote it in (following nested lifts to the root). The lifter records the owner's id as it adds each agent, so nothing is read back from a name.
- The scan (`native_ability.rs`) maps every agent it records through that table and keeps an id only for an agent of the program as checked; an agent the compiler made from no agent (a prompt route's arm) holds none, as before.
- `NativeRefusal::location` places the span through `IrFile::agent_module(id)`, the same record the interpreter's run errors use since 623. `NativeRefusal::agent_name(ir)` gives the name for the words.

`IrFile::place_of` itself reads the shown sources the interpreter keeps; a build reads the module from disk, as it did, so the placement uses `agent_module` and the existing reading. corvid-ir (Desktop's) is unchanged.

## Tested

- `crates/corvid-cli/tests/a_native_refusal_is_placed_in_its_own_agent_s_file.rs`: three programs where `src/main.cor` and `src/counting.cor` each declare `nightly`, refused in the module, in the root, and in a lifted `match` arm of the module. The first two failed on the old code (no line given); all three pass.
- Unit test `a_refusal_in_a_lifted_arm_is_held_by_its_author_s_agent`: the arm is lifted, and the refusal holds the author's `main` by id.
- corvid-driver lib (376), corvid-codegen-cl lib (81), `grounded_refusal_location`, `outage_expansion`, `native_code_lists_what_it_cannot_run`, and the CLI tests that read refusal places: `build_names_the_line_of_a_grounded_use`, `build_default_target`, `corvid_run_says_its_engine_and_falls_back`, `a_root_agent_keeps_its_own_file_on_both_engines`. `cargo check --workspace --all-targets` is clean.

Not run: Windows; the whole workspace's tests. The refusal is a build's own message, so there is no interpreter half (rule 21's "a tool is not a feature"): the interpreter runs these programs.
