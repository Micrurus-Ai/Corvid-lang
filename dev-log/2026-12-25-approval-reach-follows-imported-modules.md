# A route that reaches a dangerous tool through an imported agent is named

Market-readiness item 471, found with 445 (#1347).

## What was there

`approval_reachability.rs` starts from each route, schedule and exported agent and names (`E0110`) the one that can reach a `dangerous` tool with no `approve` on the way. It walked only the file being checked: a call into an imported module was not followed.

First, what happens today, with a route in `main.cor` calling `refund` from `refunds.cor`, whose body calls a dangerous tool with no `approve`:

- `E0101` refuses the unapproved call in `refunds.cor`, and `E0110` names `refunds.cor`'s own exported agent `refund`. So the project never compiled: the guarantee (no unapproved dangerous call) already held.
- Nothing named the route in `main.cor`. Written in one file, the same project names it.
- The approval-policy checks from #1333 (`E0108`, `E0706`) already look through the import: when the module's agent does `approve`, the route is asked for its `@approval` policy.

So the gap was naming, not a way around the guarantee. It is fixed anyway, since the rule is that the same path is said the same way in one file or across files, and the fix uses the records #1347 added with no second walk.

## What changed

- `check_approval_reachability` takes the root file's imports (`CostImports`) and walks in a *place*: the file being checked, or an imported module, each with its own declarations, its own record of its method calls (`effects::module_method_calls`, the `ResolvedModule::method_calls` #1347 added) and its own imports.
- A call into another module is resolved by the effect analyzer's `effects::imported_callee` (a `use` name or `alias.name`), not by a resolution of its own. A tool reached there is judged by its declaration in its module (`effects::find_tool`) under the approvals in scope at the call; an agent's body is walked in its module.
- A path that leaves the file being checked is reported at the call in that file that leaves it, since the dangerous call is in another file's text. The same entry point, tool and place is reported once.
- `checker.rs` passes `root_imports`, built after every module's method calls are recorded.

## Decisions

- **Report at the call that leaves the file.** A span from another file would point at unrelated text in the root file. The call that leaves is where the author of the root file can act.
- **No new error code.** It is the same finding, `E0110`, with the same guarantee id.
- **No newly refused program.** Any path this now names already has an unapproved dangerous call, which `E0101` refuses in its own module; so no release note.

## Found on the way

- A `schedule` whose target is an agent imported by `use` is not followed, by this check or by the served-question check (`served_questions.rs`, `E0747`): both look the target up in the file. Schedules do not run yet (they are warned), so this is low risk; filed for the readiness list in the PR.

## Tested

- `crates/corvid-driver/tests/approval_reach_across_modules.rs` (7): the one-file path; through a `use` name; through an alias; two modules away with the middle module calling through its own import; through a method inside the module; an exported agent as the entry point; and an imported agent that approves is not named (and is asked for its `@approval` policy). The five imported-path tests were seen failing with the change to `corvid-types` reversed.
- `crates/corvid-cli/tests/a_route_through_an_imported_agent_is_named.rs`: `corvid check` and `corvid build` both refuse with the same `E0110` naming the route.
- `cargo test -p corvid-types --lib`: 710 passed. `corvid verify --corpus tests/corpus`: only the deliberate `should_fail/tier_disagree.cor` diverges. `cargo clippy -p corvid-types`: nothing in this file.
- No example, `corvid-codegen-cl` test or `corvid-repl` program imports a module that calls a dangerous tool unapproved, so none is newly refused (and none can be, as above).

## Not tested

- A schedule targeting an imported agent (not followed; above).
- Every crate's tests: CI runs them (`full-ci`).
