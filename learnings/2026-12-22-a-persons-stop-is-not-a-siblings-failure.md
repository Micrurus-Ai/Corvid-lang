# A person's stop is not told as a sibling's failure

When the person who started a run under `corvid serve` cancels it (`POST /runs/<run>/cancel`), the error the run stops with now says "the person who started the run stopped it", the same words as the person's record of the call. Before, it said "parallel arm cancelled after a sibling failed (reversible boundary)", even when the run had no `parallel` block and nothing failed. A run that keeps traces (`traces:`) shows the new words as the error its `run_completed` event ends with.

A `parallel:` block or `parallel for` whose arm fails still cancels the other arms as before, and the run still fails with the failing arm's own error. A person's stop is not an outage, so no `try` catches it. A built server gives no run receipts yet, so a person cannot stop a run there.
