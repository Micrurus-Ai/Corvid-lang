### A stream left early is recorded at a bound of its cost (stream budgets SB-1)

**Why.** A provider reports a stream's tokens on its last chunk. A stream left early never got it and was recorded with no tokens. The ledger, `llm.usage` (lineage, `corvid observe`, the shadow daemon) and a library host's observation all counted it as nothing. Filed 2026-12-06. [Proposal](../docs/proposals/stream-budgets.md).

**What changed.**
- `corvid_runtime::runtime::bounded_usage` is the one rule for tokens a provider did not report: the reported counts are kept and the rest bounded by the prompt's and the reply's bytes. The interpreter's whole-call charge (`prompt_call_cost`) now calls it, so the runtime and interpreter no longer each carry a copy.
- `StreamRecording` keeps the rendered prompt's byte count. Every ending records through `record_stream_usage`: a count, no count, or a drop unfinished.
- The usage record and the `llm.usage` event gain `cost_bounded`, true for a billed, priced call whose tokens were bounded. `cost_known` stays false, and a provider that bills nothing costs a known $0.
- `record_model_usage` had only stream callers and is gone; whole calls record through `record_model_usage_for`.

**Found while designing.**
- *What first looked like a budget hole is not one.* The interpreter never charges a stream's cost where its loop ends, so the first plan had a second slice to do so. Then a probe showed the checker refuses any loop over a stream under a `@budget` (`E0251`, unknown iteration count), anywhere in the call tree. No budget can see one, so the slice was dropped, and the proposal records why.
- *The interpreter reads ahead.* Its stream buffers up to its backpressure, 16 chunks by default. A loop that leaves after one piece has still received, and paid for, the read-ahead. Each tier now records the text it actually received, which is what the provider charged. Native code reads a piece only when the loop asks.

**Three tiers.** Backend: spend totals count a stream left early at a bound instead of leaving it out. Frontend: a cost view can show "at most" for a bounded call. AI: an assistant that stops reading is shown, and its host charged, for what it received.

**Proof.**
- `a_stream_left_before_its_end_is_recorded_when_dropped`, extended: bounded counts, the upper-bound cost and both flags, in the record and the event, for a billed provider.
- `bounded_usage_keeps_reported_tokens_and_bounds_the_rest`.
- `a_stream_left_early_is_recorded_at_a_bound_on_both_tiers`: each tier records the bytes it received, the same prompt bound, and a cost that is never $0.
