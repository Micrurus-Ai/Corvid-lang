# A built program groups a query's totals by text

`count_by`, `sum_by` and `by_key` answer a map in the order the database
gives its keys. A built program refused all three over a `String` key.
The runtime already answered every grouped stage as ordered
`[key, value]` pairs. But the native decoder reads a `String`-keyed map
only from a JSON object, and the workspace's `serde_json` does not keep
an object's key order.

The shared decoder gains one entry point, `decode_entries_in_order`. It
reads the outermost map from its ordered pairs whatever its key, and
nothing else differently. A map inside the answer, and everything a
person or a program sends to either server, keeps its public form. So no
answer under `corvid serve` changes. A table query's answer, and only
that, is decoded with it (`decode_query_answer`), and the native refusal
is removed.

Considered: letting every `String`-keyed map accept pairs. Rejected
because it would change what both servers accept in a request body.

Tested:
- `native_table_queries.rs::a_grouped_total_by_text_is_the_same_on_the_interpreter_and_built`
  runs `count_by` and `sum_by` (of an `Int` and of a `Decimal`), grouped
  by a title, with and without a condition and over no rows, on both
  tiers. It compares the text that lists each map's keys in order, and
  the allocation counts. It passes on SQLite.
- `native_table_reads.rs`: a text-keyed group is native, and a `Bool`
  key is still refused, in the native map check's words.
- The decoder's unit test: only the outermost map reads pairs, an
  ordinary decode still wants an object, and a refused answer releases
  what it built.
- The rest of `native_table_queries.rs`, `native_table_reads.rs` and
  `corvid-public-json` pass.

Not tested: PostgreSQL locally, whose collation is where the order
matters most; CI runs it. Nor `by_key` on a table keyed by `String`: the
test's table is keyed by `Int`, which native maps do not hold.

Found: the native map refusal reads "text-held scalar", which a
first-time reader will not know. It is not reworded here, because that
message is shared with every native map check.
