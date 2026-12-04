### A call with no reported usage is charged a bound, and recorded as unknown

When a provider reports no token usage (some OpenAI-compatible servers, a misbehaving proxy), the interpreter priced the call for `@budget` as the prompt's characters over four and the reply as nothing. A token can be a single byte, so that charged a budget up to four times too little for the prompt and nothing at all for the reply. The usage ledger recorded the same call as a known $0.

**Now:**
- **The budget charge:** an unreported count is bounded by bytes, as the contract's cost bound counts tokens. The prompt is at most its rendered bytes and the reply at most its bytes, so a budget is never charged less than the call can cost (`prompt_call_cost`, with the reply's bytes from each place a call returns).
- **The ledger:** a priced call to a billed provider that reports no tokens at all is recorded with `cost_known: false`, counted with the unknown-cost calls, never as a known $0. A provider that bills nothing is still a known $0.

**Proof:** `crates/corvid-driver/tests/unreported_usage.rs` serves an Anthropic reply with no `usage`:
- the record is of unknown cost;
- at $1 a token, a budget a dollar under the prompt's and reply's bytes stops the run, and a budget of exactly that fits.

The interpreter's and runtime's 900 tests pass.
