# Require a budget proof before an agent runs

Planned syntax. A team that promises a fixed price per summary needs to know before deployment whether every request fits. The existing spending limit still matters if a provider charges unexpectedly.

## Decision

Allow a final `require_proof` marker on a money budget. A developer choosing it asks the compiler to refuse a program whose worst-case cost it cannot establish. Leave ordinary budgets alone.

```corvid-planned
model haiku:
    provider: anthropic
    name: "claude-haiku-4-5"
    input_cost_per_million: $1
    output_cost_per_million: $5

prompt summarize(text: String where len_between(1, 100)) -> String:
    route:
        _ -> haiku
    with max_tokens 200
    "Summarize: {text}"

@budget($0.003386, require_proof)
agent brief(text: String where len_between(1, 100)) -> String:
    first = summarize(text)
    return summarize(text)
```

These illustrative prices come from the [priced budget test](../../crates/corvid-driver/tests/priced_budget.rs). At most 693 input tokens and 200 output tokens per call cost $0.001693. Two calls fit exactly. A limit of $0.003 already fails with the output limit present. Removing the output limit makes the ordinary $0.003 budget compile today. Under the proposal, point to the first affected call and say “I cannot show that `brief` stays within $0.003. The reply from `summarize` has no limit. Write `with max_tokens 200` in that prompt if 200 tokens are enough.” Rechecking may then show that the budget is too small.

## One decision for every entry point

Extend the [priced budget check](../../crates/corvid-driver/src/pipeline/priced_budgets.rs) after reply schemas are measured. Keep the existing checks for unpriced billed models and unbounded loops. Use the same [cost bound and reasons](../../crates/corvid-types/src/effects/cost/model_calls.rs) as the contract. Do not sum a second estimate.

* A known bound at or below the limit passes. Preserve today's over-limit error and exact money arithmetic.
* An unknown bound with the marker is an error. Point from the budgeted agent through imported helpers to the call and its declaration. Group repeated causes by declaration. An unbounded string needs a length limit, a deployment-selected model needs a named priced route, and a missing estimate must never count as zero.
* Reject a repeated marker or a marker without a money limit. Scope the requirement to that agent and all calls it can make. Include retries and the most expensive possible route.
* Use the shared driver check for the interpreter and native build. Preserve runtime charging on both. If a deployment can override prices or models, recheck with the effective configuration before serving. Refuse startup if the proof no longer holds or cannot be checked.

## Alternatives

Always requiring a proof would reject existing programs that rely on the runtime ceiling, contrary to [stability](../stability.md). A warning cannot enforce the team's promise. A named argument such as `proof: required` looks natural, but the current compiler accepted that spelling with an unbounded reply. An older compiler must reject a new guarantee it cannot keep. The proposed marker failed to parse in that same experiment.

## Delivery

1. Share the grammar for at least one working day. Then add parsing, formatting, the shared proof check and diagnostics. Verify exact equality, one unit over, missing input and output limits, imported calls, conditional routes and unchanged ordinary budgets.
2. Exercise one program through the interpreter and a built executable with recorded replies. Compare the accepted result and the refusal for an unknown bound. Check that neither route makes a paid request. Test deployment overrides before claiming support.
3. Document the checked forms and publish the proof requirement with the existing contract bound. Provider pricing updates, automatic model changes and proofs of latency are outside this proposal.
