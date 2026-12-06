### A streamed prompt honours every clause it declares

**The defect.** The checker accepts `cacheable`, a `judged` guard, `calibrated` and `cites strictly` on a prompt that returns `Stream<String>`. The interpreter's live text stream applied none of them: the answer was streamed piece by piece and the clause was skipped, silently. A judge an author declared never ran. Native code refused these prompts by name, so the two tiers also disagreed. Found while building native streamed prompts; confirmed by running the checker on each clause.

**The rule already existed, for half the cases.** A stream of typed items with a judge, a calibration or a strict citation was answered whole, "so none of those guarantees is weakened", as its comment says. A text stream had no such rule.

**What changed.** One rule in the IR, `IrPrompt::stream_needs_whole_answer`, says when a streamed prompt declares something only its whole answer can honour: a clause that chooses its model, `escalate_to`, or one that acts on the finished answer (`cacheable`, a `judged` guard, `calibrated`, `cites strictly`). The interpreter's text and typed stream paths and native code's choice between a live stream and a whole answer all read it. Such a prompt is answered whole, with every clause applied, and its loop reads one item.

**Decision.** Considered: (a) a compile error for these clauses on a streamed prompt; (b) apply the clause when the stream ends; (c) answer whole. (a) breaks programs that are meaningful: caching a streamed prompt's answer is reasonable. (b) cannot work for a judge, which must refuse an answer before any of it is delivered. (c) is what the language already does for a `route`, and it keeps every declared guarantee. The cost is that such a prompt no longer arrives piece by piece; the reference and the learnings entry say so.

**Native.** `cacheable`, a `judged` guard and `calibrated` on a streamed prompt now run in a built binary through the ordinary call. `cites strictly` on a streamed prompt stays refused by name there.

**Three tiers.** AI: a declared judge always judges. Backend: one rule, both tiers, no silent skip. Frontend: a view over such a prompt receives one piece; the review file for served streams already asks whether a view needs to know.

**Proof.** A both-tier test: a `cacheable` streamed prompt called twice asks the model once and reads the cached answer the second time. The scan test expects the clause to run natively.
