### A built program reads a query's rows

`corvid build` used to refuse every table query by name. Now a built program runs `where`, `order_by`, `descending` and `take` as the interpreter does. A condition may hold comparisons, `and`, `or`, `not`, text tests, `== None`, a `contains` list and another table's `keys()`. This is slice 5 of [tables in native code](../docs/proposals/tables-in-native-code.md), the rows half. Aggregates are the next slice.

**One builder.** The interpreter's `table_filter` walked the IR condition and converted each value itself. A built program has no IR at run time, so a second copy would have been needed. The condition is now `corvid_runtime::tables::DeclaredQuery`, plain serde data whose compared values are holes. `DeclaredFilter::filter` is the one builder, on both tiers. Each tier supplies only how its own value becomes a column value, through the `QueryOperands` trait: the interpreter over its values, with `query_value` as before, and a built program over public JSON, with `column_from_json`, the conversion a row's fields already use. `compared_value` keeps a `Float` against an `Int` column a float, on both. The move is its own refactor commit, with every interpreter query test passing unchanged.

**Native code.** The compiler writes the query's `DeclaredQuery` as JSON beside the call. It encodes each value in the order `corvid_ir::table_query_operands` gives them, and calls `corvid_table_query`, which answers the rows as public JSON, decoded into `List<Row>` as a `get` is. The query is recorded and replayed under `table:<Table>.query`, as on the interpreter. A query is hoisted and tested like a table operation, so a `try` catches a database's failure. A bare `None` has no element type to encode by, so the code generator writes it as `null`.

**Decided.** The query description travels with the call, not in a table registered at start. It is small beside a database round trip, and the call site holds it whole. If a measurement shows the parse costs something, a table read once at start is the widening; it is written in the proposal.

**The three tiers.** The interface lists rows from a query, and a built server can now answer such a page from the same declaration `corvid serve` uses. An assistant that calls an action listing rows gets the same rows from a built program, recorded under the same step name, so its run replays.

**Tested.**
- `native_table_queries.rs::a_querys_rows_are_the_same_on_the_interpreter_and_built`: eight queries over two tables, each kind of condition, with order, `descending` and `take`, on the interpreter and as a built binary. Each tier has its own SQLite database, made by the same migration and filled by the same rows. The answers are equal, and the binary frees what it allocates.
- `native_table_queries.rs::a_try_catches_a_failing_query_on_the_interpreter_and_built`: on an unmigrated database, a `try` around a query and around an agent that queries gives its fallback on both.
- `native_table_reads.rs`: the refusal now names an aggregate (`count`), and a query of rows is native.
- Runtime unit tests: `declared_query` (holes filled in order, an inner query against its own table, the query read back from JSON; a list longer than one query sends; a float against an `Int` column) and `table_exports::a_query_answers_its_rows_in_order`.
- Unchanged and passing: the interpreter's query tests (`tables_query`, `tables_list_filters`, `tables_aggregates`, `tables_exact_columns`, `tables_multi_column_keys`, `tables_binary_columns`, `tables_grounded`, `tables_nearest`, `live_declarations`), the native table tests (reads, writes, `atomic:`, a library, a job runner), `built_server_tables.rs`, and `corvid-codegen-cl`'s unit tests. `cargo check --workspace --all-targets` is clean.

**Not tested.**
- PostgreSQL, locally. The tests run it in CI, where `CORVID_TEST_POSTGRES_URL` is set.
- A query in a built server's route, a job or a library. Each takes the same lowering as a built program's agent.

**Found and filed.** A query's aggregates and `nearest` are refused in native code. Filed at the front of the native-tables section of the backend roadmap, with what stronger looks like.

**Also measured, not built.** The list-method loop against the integer helpers (roadmap item): on 100,000 numbers, 3000 rounds of `map`, `filter` and `fold`, three runs each on an Apple M3, the helpers took 0.67 s and the loop 0.87 s. The gap is about one cycle per item. Cranelift 0.116, which the compiler uses, has a TODO where a division by a constant would become a multiply, so `n % 7` is a hardware divide. Moving to Cranelift 0.123, which does the multiply and which the workspace already pulls in through wasmtime, built with five small API changes, but measured no faster (0.94 s for the loop, 0.75 s for the helpers). The upgrade was not kept. Recorded on the roadmap item.
