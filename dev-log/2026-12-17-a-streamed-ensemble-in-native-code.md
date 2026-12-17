### A streamed ensemble runs in native code

**What changed.** Native code no longer refuses a text stream with an `ensemble`. The interpreter answers such a prompt whole and hands the loop one item; native code already makes that whole-answer call for the other whole-answer clauses (`streamed_whole`, then `corvid_stream_of_answer`), and the bridge's call already runs an ensemble for a prompt that is not streamed. Only the refusal stood in the way, so the change is the refusal, narrowed.

**Found.** A stream of typed items with an ensemble fails on the interpreter: "the value is List where its type says Step", the vote handing the loop the winning list where an item is expected. That is the interpreter's, so it is filed for Desktop as [#856](https://github.com/Micrurus-Ai/Corvid-lang/issues/856), and native code keeps refusing the typed case by name ("a stream of typed items with an `ensemble`"), never degrading.

**Tested.** `a_streamed_ensemble_votes_before_the_loop_reads_it_on_both_tiers` in `crates/corvid-driver/tests/native_prompt_streams.rs` runs a three-member text-stream ensemble on the interpreter and as a built binary, and compares the output, the recorded vote, every model call and the allocation count; it failed before the change on the refusal. Its second half holds the typed case: refused by name in native code, and failing on the interpreter, so the test fails when #856 is fixed and native code should widen. The whole streams suite (24) and the codegen unit tests (71) pass.

**Not tested.** An ensemble with `on disagreement escalate_to` on a stream, and one with `weighted_by accuracy_history` on a stream: both reach the same bridge call as the tested one, which the non-streamed ensemble test covers, but no test streams them.

**Three tiers.** The vote is the runtime's on both tiers, so what an assistant or a page reads of it (the `EnsembleVote` trace) is one record whichever tier ran the program.
