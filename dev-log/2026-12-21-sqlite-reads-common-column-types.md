# The SQLite planner reads `INT`, `BIGINT` and `VARCHAR`

Readiness item 256, found while building 254.

**What was wrong.** The planner read a SQLite column's type only under the exact name Corvid writes (`INTEGER`, `TEXT`, `REAL`). A migration a person wrote with `INT`, `BIGINT`, `VARCHAR(80)` or `DOUBLE` was refused as "a type Corvid does not create", though SQLite stores those as integer, text and real. The test of hand-written forms asked only that one of its three forms be accepted, so it passed while two were refused.

**What.** `TableEngine::Sqlite.kind_of` asks SQLite's own affinity rules after Corvid's names (`sqlite_affinity_kind`), for the three plain kinds only:

- a type naming `INT` is integer;
- then one naming `CHAR`, `CLOB` or `TEXT` is text;
- then `BLOB` is not read;
- then one naming `REAL`, `FLOA` or `DOUB` is real.

That is SQLite's order of precedence. `JSON TEXT`, `DECIMAL TEXT` and the other names Corvid writes keep their kinds, because they are matched first. Any other type, such as `NUMERIC`, `DATETIME` or `BOOL`, is still refused by name.

**Decided.**

- **Only the plain kinds.** A hand-written `TEXT` column could hold JSON or a decimal, but nothing in the database says so. Reading it as text and letting the planner report a kind change is exact. Guessing would not be.
- **A non-rowid key without `NOT NULL` stays a difference.** SQLite lets such a key hold NULL, so the planner is right to say the declaration (a required key) and the table disagree.

**Tested.**

- `dialect::sqlite_affinity_tests::a_hand_written_type_reads_by_sqlites_affinity`.
- `a_database_its_migrations_built_is_as_declared::a_hand_written_migration_the_replay_accepts_builds_a_database_the_start_check_accepts` now states the outcome of each of five forms. Three are accepted, among them `VARCHAR`, `INT` and `BIGINT`. Two are refused only for a key that can hold NULL, by the replay and the live database alike. Without the change it fails at the `VARCHAR` form.
- Also passing: corvid-runtime `--lib tables`; corvid-types `table_columns`; corvid-cli `tables_migrate`, `migrate` and `built_server_tables`.

**Not tested.** A type with an unusual spelling that SQLite's rules still read, such as `POINT`, which holds `INT`. The rule follows SQLite there, by construction, but no test says so.
