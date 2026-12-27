# A schedule of an imported agent is checked

Market-readiness item 477, found with 471 (#1359).

## What was there

A `schedule` line names the agent each run calls. Two checks start from it:

- the served-question check (`served_questions.rs`, `E0747`, #1332): a job that can reach `ask` or `choose` is refused, since no one is waiting on a job;
- approval reachability (`approval_reachability.rs`, `E0110`): an entry point that can reach a `dangerous` tool with no `approve` on the way is named.

Both looked the target up by name among the agents of the file being checked. An agent brought in with `import "./m" use nightly` is not one of them, so a job running it was not followed: a job that asks a person was accepted, though the same job with the agent in the same file is refused. The resolver never bound a schedule's target, so nothing could tell the analyses where the name came from.

The parser takes only a plain name as a schedule's target (`-> nightly(...)`), so the alias form `-> m.nightly(...)` cannot be written; only a `use` name reaches another module.

## What changed

- The resolver binds a schedule's target where a call's callee is bound (`resolver.rs`), when the name names something. A name that names nothing stays unbound, as before.
- `ScheduleDecl::target_call()` and `target_callee()` (`corvid-ast`) give the call each run makes, `target(args)`, and its callee, with the target's own span. A schedule is one call, and the analyses that follow calls follow a schedule through it.
- The served-question check follows that call with `effects::person_question_in_call`, which walks it with the effect analyzer's own `collect_expr_effects`: a call of an agent of this file, or into the module a `use` name comes from (`imported_call` / `imported_target`), is followed by the one walk the `human` effect uses. The schedule's arguments are walked too.
- Approval reachability resolves an imported target with `effects::imported_callee` on that callee, and walks the agent in its module as #1359 walks any imported call, reported at the schedule's target. The dangerous call itself is already refused in its module (`E0101`), so such a project never compiled; what changes is that the schedule is named too, as it is when the agent is in the same file.

No second resolver: the binding is the resolver's, and the call into a module is resolved by `imported_callee` / `imported_target`.

## Other places that look up a schedule's target by name

- `checker/function_effects.rs`, `agent_takes_functions_that_do_things`: an agent that is scheduled is "limited" (may not take function values that do things). It looks for a schedule in the agent's own file. An agent scheduled from another file is not known to be scheduled when its module is checked. A schedule's arguments must be literals (the runner refuses others), so no function value can reach the agent through the schedule; filed, not fixed here.
- `corvid-abi/src/app_contract.rs`: a contract schedule's `action` is set only when the target is an action of the same file; an imported action is listed without it. Filed.
- `corvid-cli/src/commands/schedule.rs` (the runner's manifest), `agent_graph.rs`, `audit_cmd.rs`, the warning `W0902` and `E0283`: use the name only to label or to name the task; the runner calls the task by name at fire time, which this slice did not test for an imported agent. Filed.
- Lowering (`corvid-ir/src/lower.rs`) drops schedules.

## Decisions

- **Bind in the resolver, not look up by name in the checker.** The resolver is the one place names are resolved; once the target is bound, every analysis that already follows a call follows a schedule with no code of its own.
- **An unknown target is still not refused here.** A target that names nothing passes the checker today (only the runner finds it). Refusing it is a new refusal of its own; filed.

## Newly refused programs

None found. Every `schedule` in `examples/`, `tests/corpus`, `crates/corvid-codegen-cl/tests` and `crates/corvid-repl` targets an agent of its own file. So no release note.

## Tested

- `crates/corvid-driver/tests/a_schedule_of_an_imported_agent_is_checked.rs` (4): the one-file job that asks; a job running an imported agent that asks through another agent of its module is refused (`E0747`) naming `nightly` → `count` → `ask` at the target; a job running an imported agent that reaches a dangerous tool is named (`E0110`) at the target, and the call is still refused in its module (`E0101`); a job running a safe imported agent checks. The `E0747` and `E0110` imported-job tests were seen failing with the source change reversed (the `E0110` one with the resolver binding in place but before the change to `approval_reachability.rs`).
- `crates/corvid-cli/tests/a_schedule_of_an_imported_agent_is_checked.rs`: `corvid check` and `corvid build` both refuse with the same `E0747`.
- `approval_reach_across_modules.rs` (7) and `a_route_through_an_imported_agent_is_named.rs` from #1359 still pass; `cargo test -p corvid-types --lib`: 738 passed; `cargo test -p corvid-resolve --lib`: 48 passed.

## Not tested

- Every crate's tests, the corpus check and clippy: CI runs them (`full-ci`).
- An imported agent's job at fire time under `corvid schedule run` (above).
