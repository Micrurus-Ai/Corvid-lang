### Recorded spends read and show exactly (XM-3a)

Lineage carried each span's `cost_usd` as an `f64`, and `observe` rounded every spend to six places. A model call's cost in a usage event that was negative or not a number was silently read as $0.

**Now:**
- **Exact on disk:** lineage's `cost_usd` is `Decimal`. It is written as a number where that reads back exactly and as decimal text otherwise (`corvid_decimal::json_number`). It is read back with `json_number::spend`, which takes either form, reads an old recording's 0.1 as exactly 0.1, and refuses a negative spend by name as a corrupt recording. The `llm.usage` event writes `cost_usd` and `journal_cost_usd` the same way.
- **Unknown, never free:** a usage event whose cost is not an amount makes the span's cost unknown (`cost_known: false`), where it used to read as $0.
- **Exact in reports:** drift, incidents, `observe list`, `observe show` and `observe explain` add spends exactly. A total past what `Decimal` holds stops at the largest amount, so a report never shows less than was spent. Spends are shown in the compiler's money format: every digit, at least three decimals. Before, they were rounded to six places, so `$0.0000001` read as `$0.000000`.
- **At the edges:** OpenTelemetry's metric takes a number, converted at the edge, and its string attribute carries the exact text. `cost-optimise` estimates shares and savings, so it converts each spend at its own edge.

**Asked for by:** frontend's answer (lineage and `observe show` must keep reading numeric recordings) and the Windows backend session's review (refuse negative spends by name; 0.1 reads as exactly 0.1).

**Proof:**
- `json_number` spend tests;
- the lineage trace test: a cost that is not an amount is unknown, not $0;
- exact comparisons in the drift, render, OpenTelemetry and ledger tests;
- the CLI's 442 tests and the runtime's 618 pass.
