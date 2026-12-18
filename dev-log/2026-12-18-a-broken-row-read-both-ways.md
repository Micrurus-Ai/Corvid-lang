# A broken row and a two-column key, read on both tiers

Two reads the native table work promised and never tested now run on
the interpreter and as a built binary, compared answer for answer
(`crates/corvid-driver/tests/native_table_rows_as_stored.rs`).

**A row that breaks its field's rule.** A `Book` row is stored through
the program, then given `copies = 5000` under `between(0, 1000)` with
plain SQL, as a row written before a rule was tightened would hold it.
Read with `get`, with a query, and with `get` under `try`, both tiers
stop the run with the same words: "a stored `Book` row breaks
`Book.copies` must be between(0, 1000): it holds 5000". On the
interpreter the words come with the span; the built binary says them as
it says every uncaught failure.

`try` catches neither. That is the same on both tiers and is kept: `try`
catches a database that fails, and a stored value that breaks its rule
is not an outage. A fallback would hide data the program's own rules
call wrong. Under `corvid serve` such a read answers its request with a
failure, not the whole server.

**A key of two columns.** A table keyed by a `String` and an `Int`, three
rows sharing key parts, is read with `get` on both columns, including a
pair that does not exist. Both tiers give "Odyssey r1 | Persuasion r1 |
Emma r1 | none". Native `get` had only been tested on a key of one `Int`.

No code changed: both behaviors were already right. The test support
gained `TestDatabase::execute`, plain SQL past the program's rules.

Tested: both tests pass on SQLite. Not tested: PostgreSQL (the tests use
SQLite only; the reads go through the same runtime table code as the
Postgres-run read tests).
