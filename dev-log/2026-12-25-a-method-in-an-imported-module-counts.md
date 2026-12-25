# A method called inside an imported module counts toward its caller's limits

Market-readiness item 445, filed and done here. It was found with #1337 (item 439).

## What was wrong

#1337 made the effect, cost and approval analyses follow a tool, prompt or agent called as a method (`account.drain()`), by reading the checker's record of what each method call reaches (`Checked::method_calls`). A method called inside an imported module was still not followed. The analyses walk an imported agent's body in its own module, and that module had not been type-checked when they ran, so they passed an empty record (`module_callee_effects` in `effects/analyze.rs`, the `E0747` walk in `effects/person_question.rs`, and `call_cost_tree` in `effects/cost.rs`, which set no record at all).

Shown before the fix with `crates/corvid-driver/tests/effects_across_modules.rs`: `flow.cor` declares `extend Account: agent drain(...)`, which calls a tool that costs `$0.50` and needs a person, and `public agent pay(account)` returns `account.drain()`. In `main.cor`, an `@trust(autonomous)` agent that calls `pay` compiled, an `@budget($0.10)` agent that calls `flow.pay` compiled, and an `@trust(autonomous)` agent in a middle module that calls `pay` compiled. Written in one file, all three are refused.

A second walk over the same ground had a second hole of the same kind: the agent walk inside a module went by name (`find_agent`), so an agent declared as a method in a module was never entered even once its call was found.

## What changed

- **`ResolvedModule::method_calls`** (`corvid-resolve/src/modules.rs`): the module's own check's record, `None` until it is checked. `ModuleResolution` gains `modules_in_import_order` (every module after the ones it imports, ties by path), `record_method_calls` (sets the record in each of the resolution's three maps that hold the module) and `for_module` (the resolution a module is checked with, built from the modules already loaded).
- **The driver checks each module once, before the root file, in import order** (`corvid-driver/src/pipeline/mod.rs`). Each module's check is given the records of the modules it imports, and the root file's check is given every record. The diagnostics come out in the same order as before (by path), and the model-name checks that depend on order still run by path.
- **The checker fills in what is missing** (`corvid-types/src/checker/imported_methods.rs`): a caller that hands it a module graph nobody has checked (the playground's `corvid-browser`, `corvid-abi-verify`) gets each unrecorded module checked once, in import order, before any analysis runs. So the guarantee does not depend on which tool called the checker.
- **The analyses read the record** through one accessor, `effects::module_method_calls`: `module_callee_effects`, the `E0747` walk and the cost of a call into a module.
- **Agents inside a module are found by `DefId`**, by one helper, `effects::agent_decl`, for the root file and a module alike, so an agent declared as a method in a module is entered, and named `Type.method` on the way `E0747` shows.
- **What an import requires of a module** (`import "./flow" requires @trust(autonomous)`, `checker/import_call.rs`) is now held by the same analysis an agent's own constraints are, through methods and calls into further modules. Before, it read the module summary made when the module was loaded, which follows neither.

## Decisions

- **Keep the record beside the module, not merged into one table.** A record is keyed by the span of the method name, a byte offset in its own file, so records of two files cannot share a table.
- **Check each module once, in import order, rather than when an analysis reaches it.** The driver already type-checked every module, after the root; moving that before the root costs nothing. Checking a module when an analysis first reaches it would have repeated the check per analysis or per importer.
- **No second resolver.** The record is the checker's own `method_calls`, made by `check_method_call` as for the root file.
- **The checker's fallback** clones the module map once per unrecorded module, so a graph of many unchecked modules is checked in time that grows with the square of their number. The driver path never takes it.

## Found, and not fixed here

- **The module summary itself** (`build_semantic_summary` in `corvid-driver/src/modules.rs`) is still made at load time, without methods or calls into further modules. The checker no longer reads it for constraints, but `corvid` import inspection and the package registry show and publish it, so what they say a module's agent composes to can be less than it does. Stronger: build the summary after the module is checked, from the same analysis.
- **`approval_reachability.rs` walks only the file being checked**, by name or as a method; it has no path into another module. Whether a route that reaches a dangerous tool through an imported agent is named some other way was not checked here. To look into. (The tainted-branch check, which asks `module_callee_needs_approval`, does follow modules, and now their methods.)

## Tested

All after merging `main` (with #1340), in WSL:

- `cargo check --workspace --tests`: no errors or warnings.
- `cargo test -p corvid-types --lib`: 710 passed. New: `a_method_called_inside_an_imported_module_counts_toward_the_callers_trust` in `tests/method_call_effects.rs` (the checker's own fallback, with a module graph no one checked). It failed before the fix.
- `cargo test -p corvid-resolve --lib`: 48 passed. `cargo test -p corvid-driver --lib`: 305 passed.
- `cargo test -p corvid-driver --test effects_across_modules`: 10 passed. New tests for trust, budget, a constraint in a middle module two modules from the method, an import's `requires @trust`, and a method within the limits that must still compile. Before the fix, the trust, budget and middle-module tests failed and the within-limits test passed; the `requires` test was added with its fix and not run against the code before it.
- `corvid verify --corpus tests/corpus`: diverges only on the deliberate `should_fail/tier_disagree.cor`, as before.

## Not tested

- The full workspace suite and the corpus gate on this machine: CI runs them.
- macOS and Windows.
- Native code: this is a check at compile time, the same for both engines; no run-time path changed.
