### A confidence floor on a native stream

**Why.** `with min_confidence X` stops a streamed answer when a piece's confidence falls below X. It was one of the two prompt clauses a built binary still refused ([native streamed prompts](../docs/proposals/native-streamed-prompts.md) NS-3).

**What was built.** The native call passes the floor and the prompt's declared confidence when it opens the stream. The meter both tiers share (NS-1) already applied the rule; the native stream gave it no floor until now. So both tiers stop at the same piece with the same reason, and a piece that reports no confidence has the prompt's declared one.

**No design choice.** The rule and its wording are the interpreter's, in one place.

**Three tiers.** AI: a compiled service stops an answer that turns unsure, as the tested program does. Backend and frontend: nothing new.

**Proof.** A both-tier test: an answer whose third piece reports 0.3 under a floor of 0.6 fails on both with "stream confidence floor breached: actual 0.300 below required 0.600"; an answer whose pieces all pass is read whole, leak-checked. The scan test now expects the clause to run natively.
