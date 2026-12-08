### An imported grounded tool's answer is a proven source

**Why.** The import fix of the same day typed a call into a module `Grounded<T>` when the callee's effect row says so. An agent declared `-> Grounded<T>` still could not return it: a second pass (`check_grounded_returns`) proves a source on every return path by reading this file's declarations, and a callee in another module was never a source. It refused a correct program.

**What changed.** The checker records the callee position of each call into a module that it typed grounded (a tool, prompt or agent), and the pass treats those calls as a source. The pass does not learn to read modules; the checker already reads the callee's effect row in the module that declares it, and there is one place that does.

**Alternative considered.** Giving the pass each module's registry and declarations. That would be a second reader of imported effect rows beside the checker's, the kind of copy the import fix removed.

**Three tiers.** Backend and AI: a retrieval tool can live in a shared module and still ground the answers of the agents that import it. Frontend: none.

**Proof.** `crates/corvid-driver/tests/imported_call_results.rs`: returned directly, from a variable and after a builtin method, under both import forms; an imported tool with no grounded effect is still refused as ungrounded.

**Found.** `check_grounded_returns` decides "is this expression grounded" from syntax, beside the checker's types that say the same. Left as it is; noted here as the next thing to fold into one answer.
