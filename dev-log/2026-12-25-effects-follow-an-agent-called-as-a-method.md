# The effect analysis follows a tool, prompt or agent called as a method

Market-readiness item 439, found with #1332 (item 393).

## What was wrong

The effect analysis (`crates/corvid-types/src/effects/analyze.rs`) collected the calls in a body only when the callee was a name: `drain(account)`. A tool, prompt or agent declared in an `extend` block and called as a method, `account.drain()`, contributed nothing to its caller. So:

- `@trust(autonomous)` passed an agent that reached a `human_required` effect through a method (shown: the same agent called by name was refused, called as a method it compiled);
- `@budget` charged a method nothing, in the cost analysis (`effects/cost.rs`), which follows calls the same way;
- the approval reachability pass (`approval_reachability.rs`) did not follow a route into a method to the dangerous tool it calls unapproved;
- a prompt method's `requires:` capability was not composed into its caller;
- the budget's check for a billed model with no price (`checker/model_prices.rs`) never saw a prompt method;
- #1332's `E0747` (`effects/person_question.rs`), which reuses the analysis's body walk, missed an `ask` reached through a method.

Agents declared as methods were also not in the analysis's call graph at all, so a method reached through another method was lost too.

## What changed

- **The checker records what each method call reaches.** `check_method_call` (`checker/call.rs`) resolves `value.name(...)` from the receiver's type, which only the checker knows. It now writes the method's `DefId` into `Checked::method_calls` (`MethodCalls`, keyed by the span of `name`). Nothing resolves a method a second time: every analysis reads that record.
- **`effects/method_calls.rs`** (new): the `MethodCalls` type, `method_call_target` (the method a callee reaches), `method_decl` (its declaration, found where the resolver recorded it) and `method_agents` (every agent declared as a method, by `DefId`).
- **`effects/analyze.rs`:** one `callee_decl` gives the tool, prompt or agent a call reaches, by name or as a method; the effect walk and the capability walk both use it. Agents declared as methods are in the call graph. `analyze_effects` and `analyze_effects_with_imports` take the checker's `MethodCalls`.
- **`effects/cost.rs`:** `call_cost_tree` costs a method as its declaration called by name; an agent method is costed by its body and named `Type.method` in the cost tree, which no agent by name can be, so the memo and the recursion guard stay keyed by name. `compute_worst_case_cost_with_types` and `compute_route_cost_with_types` take `MethodCalls`.
- **`approval_reachability.rs`:** a method call is followed like a call by name, with the receiver counted as the first argument of the approval label, as the checker counts it.
- **`checker/model_prices.rs`:** a prompt method in the cost tree is found by its `Type.method` name (through `MethodDecl::label`, the one place that name is made).
- **`effects/person_question.rs`** (from #1332): follows a method into its body too.
- Every caller outside the crate passes its `Checked::method_calls`: the ABI emitter and app contract, the agent graph, priced budgets, the REPL, effect diff, meta-verify, and differential verification (its fuzzer now type-checks each program first).

## Decisions

- **Record at the checker, do not resolve again.** The receiver's type goes through grounded, tainted and uncertain unwrapping before the method is looked up. A second lookup from the type table would have had to copy that and drift from it. IR lowering keeps its own lookup (`try_method_call`); it was not changed here.
- **A separate table, not a change to `Resolved`.** Which method a call reaches is the checker's answer, like `calc_rules` and `imported_calls`, which sit on `Checked` for the same reason.

## Found, and not fixed here

- **A method called inside an imported module is not followed.** The module is not type-checked where the analysis follows a call into it, so its method calls are unknown; `module_callee_effects` and the module semantic summary (`corvid-driver/src/modules.rs`) pass an empty `MethodCalls`. An imported agent that reaches a costly or human-only effect through a method still escapes its caller's limits. Stronger: type-check each loaded module once and keep its `MethodCalls` beside its `Resolved`. For the readiness list.
- **A call of a function value is free.** An agent cannot be a value (`BareFunctionReference`), and a lambda's calls count where it is written, so a lambda in a limited agent is caught (its `@budget` is refused as unbounded). But a lambda written in an agent with no limits and passed to one with `@trust(autonomous)` and `@budget($0.10)`, which calls it, compiles: shown with `guarded(step: (Account) -> Nothing, ...)` calling `step(account)` where `step` drains an account. The analysis treats the call of `step` as doing nothing; it neither refuses it nor assumes the worst. Stronger: a function type carries the effects its values may have, or a limited agent refuses a call of a function value it cannot see into. For the readiness list.
- Decorators on an agent in an `extend` block are refused by the parser, so a method cannot itself declare `@trust` or `@budget`; there was nothing to check there.

## Tested

- `cargo test -p corvid-types --lib`: 699 passed, after merging `main` with #1332. New `tests/method_call_effects.rs` (10): an agent method under `@trust` (with the same agent called by name as the control) and under `@budget`, a tool method under both, a prompt method under `@budget`, a method reached through another method, a method with nothing costly, two types with a method of the same name told apart, a route reaching a dangerous tool through a method, a prompt method routed to an unpriced billed model under `@budget`, and an action that reaches `choose` through a method (E0747, path `` `sort_ticket` → `Ticket.pick_team` → `choose` ``). Before the fix 6 of the first 8 failed (the two that passed are the ones that must compile); the last two were added with their fixes and not run against the code before them.
- No `.cor` program in the repository declares an `extend` block together with `@trust`, `@budget`, an action, a route or a schedule, so none gets a new refusal.
- `cargo check --workspace --tests`: no errors or warnings.
- Corpus gate: see the pull request.

## Not tested

- The full workspace suite (CI runs it). macOS and Windows.
- Native code: this is a check at compile time, the same on both engines; no run-time path changed.
