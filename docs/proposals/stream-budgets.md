# A streamed answer left early is recorded at a bound of its cost

**Status:** proposed and built 2026-12-09 by the Mac session. No grammar change. Takes up the roadmap item "An abandoned stream's cost is unknown, not estimated" (filed 2026-12-06).

## The problem

A provider reports a streamed answer's tokens on its last chunk. A stream left early never gets that chunk. This happens when a `for` loop breaks or returns, or a client disconnects. The stream was recorded with no tokens, so its cost was unknown, and every reader treated it as nothing:
- the usage ledger and its totals;
- the `llm.usage` event, which lineage, `corvid observe` and the shadow daemon's cost dimension read;
- the cost a compiled library's host reads from a call's observation handle (`corvid_observation_cost_usd`), with `exceeded_bound` on a declared bound.

The same was true of a stream whose provider ended it without a count. Native code charged an open spend observation $0 for it.

What is never at stake is `@budget`. A `@budget` agent cannot loop over a stream anywhere in its call tree, because the loop's iteration count is unknown and the checker refuses it (`E0251`, "bound the loop"). So the interpreter not charging a stream's cost where its loop ends is not a budget hole. This was considered while designing (an "SB-2" slice to charge it) and dropped: no `@budget` can see one. A streaming agent's `yield` keeps its own accounting.

The rule that already holds for a whole call is the target. The interpreter's `prompt_call_cost` bounds unreported tokens by bytes, the prompt's rendered bytes and the reply's bytes. Every supported tokenizer makes at most one token per byte, so the figure is never less than what the call cost. `unreported_usage.rs` holds it.

## The design

- **One rule for unreported tokens, in the runtime.** `corvid_runtime::runtime::bounded_usage(usage, prompt_bytes, reply_bytes)` keeps every count the provider reported and bounds the rest by bytes. It also says whether it bounded any. The interpreter's whole-call charge calls it, so there is one copy.
- **A stream records the bound however it ends.**
  - `StreamRecording` keeps the rendered prompt's byte count.
  - When the stream ends with or without a count, or is dropped unfinished, it records through `Runtime::record_stream_usage`. That applies the rule to the received text.
  - So a stream left early is in the ledger, in `llm.usage` and in the open observations at an upper bound of its cost, never $0.
- **The figure says what it is.**
  - A billed call whose tokens were bounded is recorded with `cost_bounded: true` in the usage record and the `llm.usage` event, beside the bounded counts.
  - `cost_known` stays false, because no provider said, and the ledger's totals still count it apart.
  - A provider that bills nothing costs a known $0, as before.
  - The event payload is untyped JSON, so a reader that predates the field reads it as `false`, as a missing `cost_known` reads as `true`.
- **Each tier bounds what it received.** Native code reads a piece when the loop asks for it. The interpreter reads ahead up to its stream's backpressure (16 chunks by default) and pays for what it read. Each records the text it actually received, which is what the provider charged.

## Alternatives considered

- **Characters-over-four (`estimate_tokens`).** It is what routing estimates with, but it can be four times too low, and an under-reported cost is the failure being fixed.
- **Record nothing until a count arrives.** A count never arrives for a stream left early.
- **Charge the interpreter's budget where a stream's loop ends (SB-2).** No `@budget` can contain such a loop (`E0251`), so it would add a path no program reaches.

## Across the tiers

- **Backend:** the ledger, lineage and observe totals count a stream left early at a bound instead of leaving it out, on both tiers by one rule.
- **Frontend:** a cost view can show "at most $0.004" for such a call (`cost_bounded`) instead of "unknown".
- **AI:** an assistant that stops reading a long answer is shown, and its host is charged, what it received.

## Slices

- [x] SB-1. Done 2026-12-09: `bounded_usage`, `record_stream_usage`, `cost_bounded` in the record and the event, the interpreter's whole-call charge on the same rule. Tests:
  - `a_stream_left_before_its_end_is_recorded_when_dropped` (bounded counts, upper-bound cost, the flags in the record and the event, for a billed provider);
  - `bounded_usage_keeps_reported_tokens_and_bounds_the_rest`;
  - `a_stream_left_early_is_recorded_at_a_bound_on_both_tiers` (each tier records the bytes it received and a cost that is never $0).

## Not in scope

- Estimating a streamed prompt's cost before it is sent.
- Journaling a partial streamed answer in a durable job. Its partial text is not the call's answer, so a later run calls again, and that call is recorded too.
