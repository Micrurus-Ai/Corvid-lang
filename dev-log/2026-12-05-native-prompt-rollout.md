### `rollout` in native code

**The gap.** A prompt with `rollout 10% candidate, else current` was refused by name in native code. A rollout is how a team tries a new model on a share of real traffic, which is exactly the traffic a compiled service carries.

**What was built** ([the remaining prompt clauses](../docs/proposals/native-prompt-clauses.md), NC-3).
- **The runtime makes the choice and records it.** `Runtime::choose_rollout_recorded` draws the sample (the recorded one under replay), picks the variant or the baseline, and writes `AbVariantChosen`. The interpreter wrote that record itself; it now calls the runtime, so there is one copy.
- **A small export** asks for the choice from a native binary. The lowering uses the answer to pick the model's name and that model's own sampling, then makes the ordinary prompt call, telling it the model was chosen by name with no route arm so the selection is recorded as the interpreter records it.

**Built out of order, on purpose.** NC-2 (`with provider_cache`) is next in the plan but waits on a way to observe what a built binary sends; the roadmap order allows going ahead when the next item is blocked. The proposal says so.

**Three tiers.** AI: a compiled service splits traffic between two models exactly as the tested program does, from the same seed. Backend: each choice is in the trace, and a recording replays the same choices on either tier. UI: nothing new.

**Proof.** One program calls a 50% rollout six times and a 100% rollout once, on the interpreter and as a native binary, from one seed. Both record the same choices, selections and sampling in the same order, the seed picks each model at least once, and the binary releases every allocation.
