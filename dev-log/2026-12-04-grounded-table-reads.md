### Every read of a grounded table is grounded (grounded reads GR-2)

A table declared `grounded` holds retrieved knowledge, but only a `nearest` search of it returned grounded results. A keyword lookup returned plain rows, so retrieved knowledge read by keyword carried no sources: a prompt citing it `strictly` could not be satisfied, and a hybrid search lost the sources of its keyword half.

**Now:** every read that returns rows is grounded, with the row itself as the source (`Chunk["doc-1@0"]`):
- `where` and `all` return `List<Grounded<Chunk>>`.
- `get` returns `Option<Grounded<Chunk>>`.
- `by_key` returns a map whose rows are grounded.
- A count, a sum, a least or greatest value and a list of keys quote no row, so they stay plain.

One rule decides this: `TableQuery::yields_grounded` and `TableOp::yields_grounded`. The checker's result types, its provenance analysis and the interpreter all read it, so a read is a source exactly when its type says so.

**Maintenance code is unchanged.** With GR-1, `row.source` reads as a plain value in ordinary code. `insert`, `save` and `delete` take a grounded row where they take a row, since the row is its own source, and return the program's own plain row. `Chunk { source: new, ..row }` accepts a grounded base.

**Design choices:**
- **`get` is grounded too.** The roadmap item had kept `get` plain as "the program's own read". With field reads grounded, that exception is not needed, and one rule is simpler: everything read from retrieved knowledge carries its sources.
- **A spread from a grounded row is a coercion.** It copies grounded fields into a new plain record, which drops their sources. It is recorded as such, so ordinary code is unchanged and a `@grounded_pure` agent is refused it. A strict agent can still write a grounded row back directly.
- **`E0258` is retired.** It refused a `grounded` table with no embedding column, because only `nearest` grounded. A keyword-only knowledge table is meaningful now. The code is not reused.
- **The wire shape follows the declared type.** A route declared `List<Grounded<Chunk>>` sends `{value, sources}` per row through the existing type-directed encoder; one declared `List<Chunk>` sends plain rows as before. No page changes shape unless its route's type does.

**Found and fixed, both older than this slice:**
- **A `match` could launder a grounded value past `@grounded_pure`.** With one grounded arm and one plain arm, the `match` became plain and no coercion was recorded, in either arm order. Each grounded arm the result strips is now recorded. Test: `a_strict_agent_refuses_a_match_that_drops_a_grounded_arms_sources`.
- **A grounded `match` could not be returned from an agent promising a grounded result.** The provenance analysis did not look inside a `match`. It is now a proven source when every arm is, and a name bound out of a grounded scrutinee, such as the row in `Some(row)` of a `get`, is grounded with it.

**Proof:** on SQLite and PostgreSQL, `a_keyword_lookup_of_a_grounded_table_carries_its_rows_as_sources`:
- a keyword lookup is cited strictly and the answer names only the row the lookup kept;
- an answer quoting no kept row is refused;
- a search by meaning and a keyword lookup together give an answer with both rows as sources;
- a page receives `{value, sources}`;
- a row is saved from a spread, a grounded row is deleted, and a count is a plain number.

The typing tests cover each read, a table that is not grounded, the maintenance forms, the strict agent, and a grounded table with no embedding column.

**Narrowed:** native code refuses tables by name, so these reads run on the interpreter. Native tables are on the roadmap.
