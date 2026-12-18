### A built program totals a query

`corvid build` used to refuse every aggregate stage. Now a built program answers `count`, `sum`, `min`, `max` and `keys` as the interpreter does. This is the rest of slice 5 of [tables in native code](../docs/proposals/tables-in-native-code.md), apart from the grouped stages. The design is in the proposal, written before this was built.

**One implementation.** The interpreter's `eval_table_aggregate` asked the database and added `Decimal` and `Duration` totals itself, with its own `+`. That code moved into the runtime as `Runtime::answer_aggregate`, in a refactor commit with no change in behavior, and the interpreter now answers through it:
- An `Int` total is added by the database, as before.
- A `Decimal` or `Duration` total is added exactly with `corvid_decimal` and `corvid_time`, the crates `+` calls. An overflow is their own error, which stops the run as `+` does: an arithmetic error on the interpreter, and `runtime_trap` in a built program, the path a native `Decimal` add takes.
- `by_key` answers the rows as stored, so each tier reads a row as it reads any other, a sealed column included.

**Native code.** The stage rides in the query's `DeclaredQuery`, and `corvid_table_query` answers it in its public form, decoded with the plan.

**Grouped stages stay refused.** `count_by`, `sum_by` and `by_key` answer a map.
- Native maps hold only text-held keys, so a `Bool` or `Int` key is refused by the native map check.
- A `String` key is refused by name, because its public form is a JSON object, and the workspace's `serde_json` does not keep key order. A built program would then get its keys in byte order, while the interpreter keeps the database's order, which on Postgres need not be byte order.
- The runtime already answers a grouped stage as ordered `[key, value]` pairs, so the widening is in native maps and in the answer's decoder. It is filed at the front of the native-tables section of the backend roadmap.

**The three tiers.** A dashboard's totals and an assistant's question "how many are overdue" are aggregates. A built server now answers them from the same declaration and the same code as `corvid serve`.

**Tested.**
- `native_table_queries.rs::every_ungrouped_aggregate_is_the_same_on_the_interpreter_and_built` runs each stage both ways and compares the answers and allocation counts:
  - `count` with and without a condition;
  - an `Int` and a `Decimal` `sum`;
  - `min` and `max` on a `Decimal`, on an `Option<Int>`, and over no rows;
  - `keys`.
- Before narrowing it, the same test with the grouped stages gave the expected answer on the interpreter: `count_by` and `sum_by` over a `Bool` key, `by_key` over an `Int` key.
- `native_table_reads.rs`: `count` is native, and a `String`-keyed `count_by` is refused by name.
- Unchanged and passing:
  - every interpreter aggregate and query test (10 files);
  - `a_choice_column_filters_and_groups.rs`;
  - the native table tests;
  - the runtime's table unit tests.
- `cargo check --workspace --all-targets` is clean.

**Not tested.**
- An overflowing total. A `Decimal` overflow needs stored values near its limit, and none of the tests writes one. Both tiers take the crate's own error through the paths a native `Decimal` add already uses.
- PostgreSQL, locally. CI runs it.
