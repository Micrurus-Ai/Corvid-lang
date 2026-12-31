# Declared failover

**Status:** built 2026-12-01.
**Owner:** backend and AI (Mac session).
**Roadmap:** filed by model prices MP-1 in the [backend-ai-roadmap](../backend-ai-roadmap.md).

## The problem

When a call to a model in the `corvid.toml` catalog failed, the runtime moved it to the cheapest other catalog model that kept the primary's declared constraints (`compatible_fallbacks_for`). A model that declared no constraints accepted every candidate. So a failed call could move to an unrelated provider, at a different price and privacy posture, and no line of source or configuration had chosen it. That breaks the rule that a consequential policy is never a hidden default: where a person's prompt goes is a privacy choice, and what it costs is a cost choice.

## The design

```toml
[llm.models.openai_fast]
provider = "openai"
privacy_tier = "hosted"
fall_back_to = ["anthropic_deep"]
```

- **Failover is declared.** A failed call moves only to the models its entry names in `fall_back_to`, in the order written. With no `fall_back_to`, a failed call fails.
- **A declared fallback keeps the model's needs.** Each must keep what the model declares: capability, output format, privacy tier, jurisdiction, structured output, tool calling, embeddings, context window, input kinds and tasks. One that does not, that names no model, or that names the model itself is refused when `corvid.toml` is read, with the reason ("`backup` is not in the jurisdiction `EU`"). It is never skipped silently when a call fails.
- **The author's order.** The candidates are tried in the order written, not cheapest first, because the author may prefer a dearer but closer model.
- **Same provider allowed.** A fallback may share the primary's provider (another model of the same provider during a model's outage). The old rule refused it only because no one had chosen it.
- Each move is still traced as `llm.provider_failover`, and the call is priced as the model that answered. Since 2026-12-29 the interpreter charges its budget at that price too, as native code did, and `@budget` and the contract's bound count the dearest model a call can reach.

## Across the tiers

- **Backend:** an outage moves to a model the deployment chose, and nowhere else.
- **Frontend:** nothing changes on the page. A person's data never reaches a provider their organization did not configure.
- **AI:** an assistant's call fails over by the same declaration, so it cannot reach a model the author did not choose either.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Keep implicit failover, but only among constrained models | The constraints say what a model needs, not where a call may go. A constrained model could still move to another provider at another price that no one chose. |
| Declare failover on the `model` block in source | Declared models are not in the runtime catalog's routing yet (filed). The catalog is where routing lives today, and a deployment changes it without rebuilding. The source form can come with that item, reading the same rule. |
| `fails_over_to` | `fall_back_to` reads as a plain description of what happens. |

## Not in scope

- Declared models as routing candidates (its own roadmap item, now unblocked).
