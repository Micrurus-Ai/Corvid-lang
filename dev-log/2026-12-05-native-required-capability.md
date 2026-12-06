### A required capability or output format in native code

**The gap.** `requires: expert` and `output_format: strict_json` on a prompt were refused by name in native code. They are how an author says what a model must be able to do and lets the runtime pick the cheapest one that can.

**What was built** ([the remaining prompt clauses](../docs/proposals/native-prompt-clauses.md), NC-6).
- **The runtime selects and records.** `Runtime::select_cheapest_model_recorded` picks the cheapest declared model that qualifies and writes `ModelSelected`. The interpreter wrote that record itself; it now calls the runtime.
- **A small export** answers the model's name to a native binary. The prompt call then takes the name, as it takes every model name.
- **Sampling for a model known only at run time.** Each declared model's sampling is known at compile time, so generated code compares the selected name with each declared model's and picks that model's settings.
- **Routes and rollouts are held to the format.** The prompt's `output_format:` is passed to the prompt call, so a model a route arm or a rollout chose must produce it, as on the interpreter. Native code skipped that check before, which did not matter while the clause was refused.

**A bug caught before it shipped.** The first native run released the selected model's name after the prompt call had already taken it. The leak detector, which every native test here runs under, reported the double free.

**Something to know.** A declared model is a candidate for selection only when it names a provider, on both tiers. A program whose models name none fails with "no eligible model", listing no models.

**Three tiers.** AI: a compiled service picks the same model for the same requirement as the tested program, at the same price ranking. Backend: every selection is in the trace on both tiers. UI: nothing new.

**Proof.** Four prompts run on both tiers: one requiring an expert model, one a basic one (which picks the cheaper model), one requiring an output format, and one with a route and an output format. Both tiers record the same selections and send the same sampling, in order, and the binary releases every allocation.
