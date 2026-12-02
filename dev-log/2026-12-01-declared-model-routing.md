# 2026-12-01: declared models take part in capability routing (DM-1)

**What shipped.**
- `IrModel` and `ModelDeclaration` carry a model's routing fields (`capability`, `output_format`, `privacy_tier`, `jurisdiction`, `latency_tier`) and its context window, on every tier.
- A declared language model with a provider and the provider's id is registered as a routing candidate, priced by its declaration.
- Capability selection and model description read one merged catalog: the declared candidates beneath `corvid.toml`, whose entry of the same name overrides a declaration and, when it gives no price, keeps the declared one.
- An embedding, transcription, speech or image model, or a model with no provider, is never a candidate.
- A `requires:` prompt that could choose a declared model a billed provider serves with no price is `E0261`.
- [Proposal](../docs/proposals/declared-model-routing.md).

**Why ahead of order.** The model substrate reference (13.2) shows `requires:` choosing among declared models, but the runtime chose only from `corvid.toml`. A program written as documented reached none of its own models, which misled users. Declared failover unblocked it.

**Found and strengthened.** The checker ranked a capability the language does not know above `expert`, as the reference says. The runtime's routing and failover matched an unknown name only to itself, so `requires: expert` could refuse a `frontier` model the checker accepted. Both now read `corvid_ast::capability_satisfies` and `capability_rank` (own commit).

**Decisions.**
- An unpriced billed candidate is refused, not ranked last: ranking it would decide what an unknown price means, so the source says the price.
- A declared model joins routing, never failover. Failover stays where `fall_back_to` declares it.

**Tests.** `crates/corvid-driver/tests/declared_model_routing.rs`:
- the cheapest declared model meeting `basic`, and the dearer one for `expert`, with the embedding model and the provider-less model passed over;
- a deployment entry overriding the capability and keeping the declared price;
- a routed call reaching the provider with the provider's model id;
- `E0261`, and a model its provider does not bill going unpriced.

The `corvid-ast` lattice test, and the corpus unchanged.
