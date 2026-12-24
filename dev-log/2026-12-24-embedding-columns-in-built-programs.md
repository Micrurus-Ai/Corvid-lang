# Embedding columns in a built program

Backend and AI roadmap, "A query's grouped stages and `nearest` are refused in native code", the part still open. Proposal: `docs/proposals/embedding-columns-in-built-programs.md`. This entry covers slices 1 and 2: storing and reading the column, then `nearest`.

## What changed

- A built program writes and reads a table whose columns hold `Embedding<m>` or `Option<Embedding<m>>`: `insert`, `add`, `save`, `delete`, `get` and a query's rows.
- The vector crosses the table bridge as the native tensor's own JSON, and only there. `NativeValues.table_row` is true only for the three table-bridge coders (`decode_answer`, `decode_query_answer`, `corvid_json_encode_stored`).
  - The public coders gained `embedding` hooks and `writes_embeddings`, all refusing by default. So a route, an action, a tool or `to_json` still has no embedding form, and a record's embedding field is still left out of public JSON.
  - Codegen asks `native_table_row_form`, which allows an embedding beside a `Secret`, only for a table call's arguments.
- `tables::row_bridge::RowBridge` is what a built program's row crosses with. It holds the `Sealing` a sealed column already used and the new `Embeddings`: each embedding column's declared model and its identity from `Runtime::embedding_identity`. `DeclaredTable` gained `embedding_models`, written by `from_ir`, so the compiler and the interpreter describe a table from one place. Before a table is used, the bridge runs `Runtime::check_embedding_models`, as the interpreter does.
- `embedding_column::column_value` and `vector_from_column` are the one way a vector is stored and read back (Corvid's bytes, or pgvector's text on PostgreSQL). The bridge and the interpreter both call them.
- `corvid_ir::table_not_native` no longer refuses an embedding column, and the runtime's second check of the same rule lost its copy.
- `nearest` runs in a built program. `Runtime::answer_nearest` is the one ranking: the take refusal, the database's ranked read with the column model's identity, each stored vector read back, an absent optional vector skipped, and `rank_nearest`. The interpreter's `eval_nearest` calls it and keeps only turning each row into its value and wrapping it in a `Ranked` (grounded when the table is). A built program sends the vector as an operand of its `DeclaredQuery`, whose new `nearest` names the column, and gets each row back as `{"item", "score"}`.
- Native code holds a `Ranked<Row>` as a record per row type (`ranked_record`), as it holds a `Conflict<Row>`, under a new band of ids, `corvid_types::RANKED_RECORD_IDS`. The bands test checks it against every other band. `NotNativeReason::TableAggregate` had no use left and is gone.
- A reversible run that writes to a table with an embedding column marks its log unrestorable, as a `Secret` column does: the row cannot be written back from public JSON.

## Found and fixed

- **The interpreter could not read back an optional vector it had stored.** `from_column` never unwrapped `Option<Embedding<m>>` before its embedding arms. So inserting a row whose optional vector was `Some(...)` failed on the row the insert answers. Existing tests only stored `None` there. Fixed by reading through `vector_from_column` with the payload's type. The file is the interpreter session's; that session was told before the change.

## Filed

- A reversible action that writes an embedding row fails on the interpreter, because `record_change` encodes the row as public JSON first. It should mark the log unrestorable, as the runtime now does. Told to the interpreter session.
- A `match` arm on an `Option<Embedding<m>>` that calls a method is refused natively. That is the general native narrowing for method calls in arms, not something embedding-specific, so the test calls a helper agent instead.

## Decisions

- The vector crosses in the tensor's JSON form inside the process, over a public JSON form for `Embedding`, which would let a vector leave without its model, and over writing the stored bytes in generated code, which would be a second copy of the format.
- The ranking moved into the runtime, over a native twin of the interpreter's: the two would drift on ties, absent vectors or the `take` refusal. The interpreter's error words are kept, since a table and its record share a name. The one difference is a stored row with two broken columns: the embedding column's error now comes first.
- A bridge context beside `Sealing`, over passing an identity in every column conversion: the conversions without a context keep refusing, so nothing that is not a built program's row can store a vector.

## Tested

- `crates/corvid-driver/tests/native_embedding_columns.rs` (`--features local-models`, tiny local model, no provider):
  - The same program on the interpreter and built: insert with and without an optional vector, a taken key, `get`, and a query with a condition, with the same answer and every allocation released.
  - A database the interpreter wrote, read by the built binary, and the other way round.
  - `nearest` with a condition and `take`, by an optional and a required column: the same rows, order and scores on both engines, and a row with no vector is not a candidate.
  - Both fail before this change, the interpreter one on the optional vector.
- Plan round trip: `an_embedding_reads_back_with_its_model`. Table registration: `registration_reads_the_tables_in_order_and_refuses_what_native_code_does_not_run`, updated. The `Ranked` record: `each_row_type_gets_one_record_with_the_interpreter_s_fields`. `build_default_target` now refuses a `grounded` table, since `nearest` builds.
- Run: the workspace check with every target; the runtime, public JSON, codegen, interpreter and driver library tests; the native table, embedding, nearest and local-embedding driver suites; `build_default_target`.

Not tested here: PostgreSQL, whose code path is the interpreter's own `vector_from_column` and `check_embedding_models`. It is slice 3, with CI's pgvector.
