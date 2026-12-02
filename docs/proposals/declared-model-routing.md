# Declared models in capability routing

**Status:** built 2026-12-01.
**Owner:** backend and AI (Mac session).
**Roadmap:** filed by model prices MP-1 in the [backend-ai-roadmap](../backend-ai-roadmap.md), unblocked by [declared failover](declared-failover.md).

## The problem

A prompt with `requires: <capability>` runs on the cheapest model that has it. The [model substrate reference](../internals/effect-spec/13-model-substrate-shipped.md#132-capability-based-routing-slice-b) shows the candidates as `model` declarations in the program:

```corvid
model haiku:
    capability: basic

model opus:
    capability: expert

prompt legal_analysis(t: String) -> String:
    requires: expert
    "Analyze {t} for precedent"
```

But the runtime chooses only from the `corvid.toml` catalog. A declared model's `capability:` and price never reach it, because the IR keeps neither the capability nor any other routing field. A program written as the reference shows routes to nothing it declared. That misleads users, so this goes ahead of the remaining order.

## The design

- **The declaration carries its routing fields.** The IR keeps a model's `capability`, `output_format`, `privacy_tier`, `jurisdiction` and `latency_tier`, as written. The runtime's model declaration carries them to every tier, as it carries prices.
- **A declared language model is a candidate.** A model with a provider and a provider id (`provider:`, `name:`) that is not an embedding, transcription, speech or image model joins capability routing with what it declares, priced by its declared price. A model with no provider has nowhere to send a call, so it is never chosen.
- **A deployment still decides.** A `corvid.toml` entry of the same name overrides the declaration's routing fields and price, as it already overrides a declared price.
- **No assumed price.** Routing picks the cheapest candidate, and a billed provider's model with no price would rank as free. So a declared candidate with a billed provider and no price, in a program with a `requires:` prompt that could choose it, is a compile error naming the model and the two price fields. The catalog keeps its own rule for its own entries.
- **Failover stays declared.** A declared model joins routing, never failover. It falls back only where a `corvid.toml` entry's `fall_back_to` says.

## Across the tiers

- **Backend:** routing reads the program's one declaration, as the reference always said.
- **Frontend:** no change. The contract's cost bound already prices a prompt's named models.
- **AI:** an assistant's call routes by the same declared candidates, so it reaches only models the source declares or the deployment configures.

## Alternatives considered

| Alternative | Why not |
| --- | --- |
| Keep routing catalog-only and correct the reference | It would leave a prompt's `requires:` unable to reach the models its own file declares, and the declaration would repeat in `corvid.toml`. |
| Rank an unpriced candidate last instead of refusing it | It would silently decide what an unknown price means. The source should say the price. |
| Make every declared model a failover target too | That is what declared failover removed. |

## Slices

- [x] DM-1 (2026-12-01). The IR and the model declaration carry the routing fields. Declared language models with a provider join capability selection, `corvid.toml` overriding them. The compile error refuses an unpriced billed candidate.

## Not in scope

- Failover declared in source (`fall_back_to:` on a `model` block); it can follow, read by the same rule.
