### `ensemble` and `calibrated` in native code

**The gap.** An `ensemble` asks several models at once and takes the answer most of them give; `calibrated` records how often each model's answers are right, which a weighted ensemble uses. Native code refused both by name.

**Why together.** `calibrated` writes to a store only a weighted ensemble reads, and leaves nothing in the trace, so it can be proven only through one.

**What was built** ([the remaining prompt clauses](../docs/proposals/native-prompt-clauses.md), NC-5 and NC-9).
- **The native prompt call runs the ensemble.** The compiler writes the members, whether the vote is weighted and the escalation model as JSON, each with its resolved sampling. The call records each member's selection in order, asks all members at once, decodes each answer, votes, and sends a disagreement to the escalation model when there is one. Every decoded answer but the winner is released.
- **The vote and its record are the runtime's.** `Runtime::ensemble_vote` (plain majority, or weighted by each member's recorded accuracy for this prompt) and `record_ensemble_vote` are called by the interpreter too, which did both itself.
- **`calibrated` on every native prompt.** When a model's response carries a correctness observation, the call records it with the answer's confidence, for an ensemble member and for an ordinary prompt alike.

**Narrowed, and said so.** The vote is over each answer's text. For an answer that is not text the interpreter writes its own value form, which matches the public JSON only for whole numbers and booleans, so an ensemble with any other answer type is refused by name. The widening, filed in the proposal, is to vote on the public JSON on both tiers.

**Test tools.** With `CORVID_TEST_MOCK_LLM=1`, a reply named `prompt@model` is that model's answer, and `CORVID_TEST_MOCK_LLM_CALIBRATION` names which models' answers are reported correct. Members are asked at once, so they cannot share one reply queue.

**Three tiers.** AI: a compiled service gets the same consensus answer, from the same weights, as the tested program, and the vote is in the trace. Backend: one vote and one record for both tiers. UI: nothing new.

**Proof.** A weighted, calibrated three-member ensemble runs twice and a two-member ensemble that disagrees runs once, on both tiers. Both record the same selections in order, the same votes (members, answers, winner, agreement, weights `[1, 0, 0]`, escalation) and the same set of model calls with each member's sampling. Two of three members say "beta", and the one that has been right wins. The binary releases every allocation, the losing answers included.
