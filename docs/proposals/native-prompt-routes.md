# Guarded prompt routes in native code

**Status:** GR-1 and GR-2 built 2026-12-04. No grammar change: `route:` with guards is already parsed, checked and run by the interpreter. This makes native code run it the same way instead of refusing it.
**Owner:** backend (Claude Code, Mac session).
**Roadmap:** "Native prompts honour only part of a prompt's clauses" in [backend-ai-roadmap](../backend-ai-roadmap.md), whose list names guarded routes next after sampling.

## The problem

```corvid
model quick:
    provider: openai
    name: "gpt-4o-mini"

model careful:
    provider: openai
    name: "gpt-4o"

prompt answer(question: String, account: Account) -> String:
    route:
        account.tier == "enterprise" -> careful
        question.length() > 400 -> careful
        _ -> quick
    """Answer {question}"""
```

Choosing the model by the input is how a team keeps quality where it matters and cost down everywhere else. Native code refuses a prompt with a guarded route (`PromptClauseNotNative`), so a program that uses one runs only on the interpreter. Since #235, native code records which arm chose the model for an unconditional route; a guarded route is the case that needs it most.

## The design

1. **Each guard becomes an agent.** Before lowering, a native IR pass lifts each guard of each prompt into a synthesized agent `__route_answer_0(question: String, account: Account) -> Bool` whose body returns the guard, as `outage_lift` already lifts a failing `match` arm into an agent. The guard sees the prompt's parameters by name, exactly as on the interpreter.
2. **A guarded call chooses its arm in the IR, where the expansion already puts it.** A prompt call can fail, so the outage expansion (`dup_drop/propagation.rs`) already hoists every prompt call into its own `let`, after its arguments. That is where the rewrite goes: when the hoisted call is to a prompt with guards, its arguments are bound to locals, the lifted guards are called with those locals in order in `if` statements that assign the arm to a local (a wildcard arm ends the chain; with none and no guard holding, the arm is -1), and the prompt call carries that local (`IrCallKind::Prompt` gains an optional `route_arm`, set only by this rewrite). The ownership pass runs after the expansion, so it places the guards' retains and releases like any other call's: nothing is hand-written in lowering. A prompt call is a statement by then wherever it appeared, so no position is left out.
3. **Lowering passes the arm through.** The model for the chosen arm comes from a table of the route's model names, and the arm goes to `corvid_prompt_call_typed`'s `route_arm`. The runtime records `ModelSelected` with that arm, through the same `Runtime::select_named_model_recorded` the interpreter uses. An arm of "none" fails the call with `NoMatchingRoute`, the interpreter's error, which is not an outage and stops the program as on the interpreter.
4. **A guard that can fail** (one that calls a tool or a prompt) is refused natively by name in GR-1, since the guard calls are placed after the expansion has run. GR-2 runs the rewrite before the expansion's own hoisting so a failing guard unwinds like any call; in a library its failure then returns to the host (library failures LF-1).

## Alternatives considered

- **Evaluate the guards inline in prompt lowering**, binding the prompt's parameters to the lowered argument values. It needs no new IR, but the guards would sit outside the ownership pass, so every retain and release for a guard reading a `String` or a record would be written by hand in lowering. That is the kind of code that leaks or frees twice. Refused.
- **Call the lifted guard agents from prompt lowering with the lowered argument values.** It reuses the agents, but passing a value to an agent depends on the callee's borrow signature and the caller-side peepholes the ownership pass sets up; repeating that convention in prompt lowering is a second copy of it. Refused for the rewrite in the expansion, where the ownership pass sees the calls.
- **Let the runtime evaluate the guards.** The runtime cannot run IR; it would need a second evaluator, which is what [one approver evaluator](one-approver-evaluator.md) removed for approvers. Refused.
- **Refuse guards in native code permanently.** It is honest, but it keeps the most cost-relevant prompt clause off native code. Refused under "narrowing is temporary".

## Across the tiers

- **Backend:** a compiled service routes by input as the interpreter does, and its trace shows which arm chose the model and what it was expected to cost.
- **Frontend:** nothing changes in the source a screen calls. The same prompt can serve a page in a native build without being rewritten.
- **AI:** an assistant's tool call through a compiled action is answered by the model its route chooses, and a person reading the trace sees why that model was chosen.

## Slices

- [x] GR-1 (2026-12-04). The lifting pass and the rewrite in the expansion, `IrCallKind::Prompt`'s `route_arm`, lowering through the arm's model and `route_arm`, `NoMatchingRoute`, and the native refusal of guarded routes removed. A parity test runs one prompt whose guard holds and one that falls to `_`, and compares the answers and the `ModelSelected` events (model and arm) on both tiers, under the leak detector, with a `String` and a record argument read by the guards. A guard that can fail is refused by name. Tests: `a_guarded_route_chooses_the_same_arm_on_both_tiers`, `a_route_with_no_matching_arm_fails_on_both_tiers`.
- [x] GR-2 (2026-12-04). A guard that can fail. Built more simply than planned: the rewrite stays where it is, and its chain of `if` statements passes through `expand_block` like any statements, so a failing guard call is hoisted and tested and unwinds like any. Test: `a_route_guard_that_calls_a_tool_runs_natively` (a tool's answer chooses the arm; its failure reaches a `try`). Library test, added 2026-12-08 with library failures LF-4: `a_failing_route_guard_inside_a_library_returns_a_runtime_error`, where a guard that divides by zero returns a runtime error to the host before the model is asked, and the next call answers.

## Not in scope

- The other refused clauses (conversation, `min_confidence`, caching, judges, escalation, ensembles and the rest), each its own widening on the roadmap.
