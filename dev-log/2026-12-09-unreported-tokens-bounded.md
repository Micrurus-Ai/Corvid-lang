### A whole call's unreported tokens are bounded by bytes on both tiers

**Why.** Building NS-6b-3b found that a native prompt call whose provider reports no tokens was charged $0, or the prompt's declared cost. The interpreter charges the same call its tokens bounded by bytes (`prompt_call_cost`, held by `unreported_usage.rs`). So a budget could let a native call through that the interpreter would stop, and the native test had to report tokens to make both tiers agree. Filed and fixed the same day, per "make what you find stronger".

**What changed.**
- **The runtime's record.** The whole-call record bounds unreported tokens with `bounded_usage`, the rule SB-1 made the one copy for streams and the interpreter's charge. It uses the rendered prompt's bytes and the reply's (`reply_text_bytes`, moved from the interpreter into the runtime as its one copy).
  - The usage ledger marks such a call `cost_bounded` (`cost_known` stays false), as a stream left early is marked.
  - The open native budget scopes are charged the bound.
- **The declared-cost fallback.** `charge_declared_when_unpriced` charges a call its declared cost when the model's price charges nothing for any token, the interpreter's "a priced cost of zero falls back to the declaration". Before, it asked whether the call's reported tokens cost nothing, which with no tokens reported was always true.
- **Removed.** `record_model_usage_for` had no callers left.

**Proof.** `a_streaming_agents_model_calls_are_held_to_its_budget` no longer reports tokens natively. Both tiers bound the same bytes and stop at the same call. With the whole-call record unbounded, the binary charges $0 and never stops. The ledger, observe and lineage readers' tests pass with the new flag.
