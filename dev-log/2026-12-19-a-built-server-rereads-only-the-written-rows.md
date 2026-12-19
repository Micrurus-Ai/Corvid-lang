# A built server re-reads only the rows a commit wrote

A follow-up to [live routes in a built server](../docs/proposals/live-routes-in-a-built-server.md), on #1016, from the backend roadmap item "A built server re-reads a live query whole after every commit".

After a commit, `corvid serve` reads only the rows the commit wrote, under the live query's own condition, and places them among the rows it last sent. It does this when the commit names few rows (64 at most) and the query's order lets it place them exactly. A built server's route runner read the whole query every time. The frames were the same, but the database did work in proportion to the whole result on every commit. Now the runner does what serve does.

## How it works

- **The order.** Serve's `row_order` moved into the runtime as `RowOrder::of_live_query` (a pure move, in its own commit). The code generator writes the order into the live entry of the route table. A query whose order cannot be reproduced exactly has none, and every commit reads it whole, as under serve.
- **The filter.** The interpreter's `written_keys_filter` moved into `corvid_runtime::tables::written_keys_filter` (a pure move, in its own commit). It reads the key texts and builds the condition. Each engine converts a key's value to a column value its own way: the interpreter decodes the typed value, and native code uses `compared_column`, as for every value its queries compare. During a re-check, `corvid_table_query` adds the condition to the query on the delivered table.
- **The merge.** The runner merges the rows it read with `merge_rechecked`, serve's function. When a row cannot be placed, it answers `{"whole": true}`, and the server asks again with `whole` set. Serve re-runs the query in the same case.
- **Proof.** The runner's answer now carries `read`, the number of rows the query returned. The server ignores it; tests read it.

## Tested

- `built_server_live::a_built_server_rereads_only_the_rows_a_commit_wrote` runs the built handler with a commit that wrote one row among four. It reads 1 row and gives the rows and the `added` frame the whole query gives. Asked with `whole`, it reads all 4. It fails before this change, because the runner printed no `read`.
- `built_server_live::a_built_server_serves_a_live_route_as_corvid_serve_does` still matches serve frame for frame, with its commits now re-checked on the built server.
- Unit tests: `live_runner_exports` (10, three new: few rows read alone, an unplaceable row asks for the whole query, and no re-check with `whole`, without an order, or past 64 rows); `live_recheck` (3).
- Serve unchanged: serve's live feed tests (8, including the rows-read checks at scale) and `tables_multi_column_keys` (3).

## Not tested

- The `whole` re-ask from a running built server. The runner's side is unit-tested. The server's second ask is not driven by a test, because a database filtered to the written keys never returns another row.
- Postgres, where text keys have no exact order, so every commit reads the query whole: the same rule as serve, not exercised on the built server.
