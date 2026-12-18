### A streamed ensemble of typed items in a built program

A prompt that returns `Stream<T>` of typed items and declares an `ensemble` ran on the interpreter from #862, and a built program refused it by name. It now runs in a built program too (#924), so the feature runs on both tiers.

**What it took.** Lifting the refusal in `prompt_support.rs`. The refusal dated from before the interpreter ran such a prompt: then, the interpreter's vote handed the loop the winning list where an item was expected. Native code already answers a typed stream whole when a clause needs its whole answer, as for one with a `route`, and the shared rule (`IrPrompt::stream_needs_whole_answer`) counts an `ensemble` as one. Its ensemble call already decodes each member's answer with the prompt's whole-answer type, votes on their texts, and records the vote. So the members' lists are voted on whole, and the loop reads the winner item by item, as on the interpreter.

**The three tiers.** Several models agreeing on a plan's steps before an interface shows them one at a time now ships in a built server or program. It records the same vote an assistant's run is replayed from.

**Tested.**
- `native_prompt_streams.rs::a_streamed_ensemble_votes_before_the_loop_reads_it_on_both_tiers`: its typed half now runs both ways. Three members, two of which agree on a two-item list. Both tiers read `[pack][go]` and record the same vote and calls, and the binary frees what it allocates.
- The whole file (24 tests) and `corvid-codegen-cl`'s unit tests pass.

**Not tested.**
- An ensemble with an escalation model on a typed stream. It takes the same call, which escalates on disagreement for every answer type.
- A live model. The tests use the mock adapters.
