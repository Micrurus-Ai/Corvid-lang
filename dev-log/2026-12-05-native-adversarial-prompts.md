### `adversarial` pipelines in native code

**The gap.** An `adversarial:` prompt has one prompt propose an answer, a second challenge it and a third adjudicate, and records whether the adjudicator found a contradiction. Native code refused it by name.

**What was built** ([the remaining prompt clauses](../docs/proposals/native-prompt-clauses.md), NC-8).
- **The call is expanded in place.** The expansion that already rewrites a guarded prompt call rewrites a call to an adversarial prompt: the proposer is called with the call's arguments, the challenger with the proposal, and the call itself becomes the adjudicator's, with both. They are ordinary prompt calls, in the interpreter's order, so a failure in any unwinds like any failing call and the ownership pass, which runs after, treats them like any.
- **The verdict is the runtime's.** The adjudicator's call carries the name of the prompt it adjudicates for. The native prompt call already holds that call's two arguments, the proposal and the challenge, and its decoded answer, the verdict; when the answer is accepted it hands the three to `Runtime::record_adversarial_verdict`, which reads the contradiction flag and writes the two records. The interpreter wrote them itself; it now calls the runtime.
- **A stage is checked before the build.** The native-ability scan refuses, by name, an adversarial prompt whose proposer, challenger or adjudicator uses a clause native code still refuses, or is itself adversarial.

**Simpler than planned.** The plan expected a lifted agent and a new IR form for the recording step. Neither was needed: the IR gained one optional field on a prompt call, and the recording step fell out of what the prompt call already holds.

**Three tiers.** AI: a compiled service runs the same three calls and records the same verdict, so a contradiction is visible in production as in testing. Backend: one record for both tiers. UI: nothing new; a console that shows adversarial results reads the same events.

**Proof.** One pipeline runs on both tiers. Both record the proposer's call, the challenger's shown the proposal, the adjudicator's shown both, the contradiction with the two texts and the verdict, and the completion, in the same order, and the binary releases every allocation.
