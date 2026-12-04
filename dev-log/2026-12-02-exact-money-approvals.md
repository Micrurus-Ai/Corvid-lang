### Approval limits, eval bounds and the ABI hold money exactly (XM-3b)

**Now:**
- **One reader for `$` amounts:** every `$` amount in the grammar is read from its written digits by one function, `parse_cost_literal`. The `cost:` dimension had its own exact copy, while `@approval(max_cost_usd: ...)` and `assert cost` went through a float.
- **Approval limits:** an approval's `max_cost_usd` is exact through the AST, the contract, the approval queue, the approver UI payload and the `corvid approvals` reports.
  - The queue's SQLite store keeps the limit as exact text in a new `max_cost` column, which is added to existing stores when they open. The old `max_cost_usd` number column is still written for older readers. A row written before this change has no text and reads its number exactly: 0.1 reads as 0.1.
  - The reviewer's headline shows the limit's every digit. It used to round to cents, so a $0.005 limit read as $0.01.
- **Eval bounds:** `assert cost` in an eval compares the trace's exact total to the bound with no tolerance.
- **The ABI:** the budget, projected cost, cost envelope, generated approval limit and cost at an approval site are exact, written through `json_number`. Every written amount keeps its JSON number, so the descriptor hash doesn't change. The approver's host ceiling crosses the C interface as a number and is compared exactly. The C catalog and the generated Rust and Python bindings show numbers, converted at that edge.

**Found and fixed:** XM-3a writes a recorded cost as decimal text when no number holds it. Three readers of the `llm.usage` cost read it only as a number, so they would have skipped such a cost: the eval trace assertions, the eval report and the cost frontier. They now use the one spend reader; that fix went into #139.

**Found and filed (XM-3c):** the shadow daemon's budget invariant adds up a trace's routing estimates, never what its calls actually cost, and compares them as floats.

**Proof:**
- `a_cost_limit_is_stored_exactly_and_an_older_store_still_reads`: an approval limit no float holds is stored and read back exactly across a reopen, and an older row's 0.1 reads as exactly 0.1.
- Exact comparisons in the parser, ABI, approval contract, serve approval and binding tests.
- The workspace checks on all targets. The interpreter's 299 tests, the parser and ABI suites, and the approval tests in the runtime and CLI pass.
