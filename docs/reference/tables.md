# Tables

A `table` is a record type whose rows are stored in a database the
program declares. Rows come back as typed records, so the fields a
program reads are checked like any record's: renaming a column reports
every read of it at compile time. SQL text never appears in source.

```corvid
database library:
    engine: sqlite
    location: env("LIBRARY_DATABASE")

table Shelf:
    key shelf: Int
    owner: String
    title: String where len_between(1, 80)
    note: Option<String>
```

<!-- corvid-context database
database library:
    engine: sqlite
    location: "library.sqlite"
-->

<!-- corvid-context library
database library:
    engine: sqlite
    location: "library.sqlite"

table Shelf:
    key shelf: Int
    owner: String
    title: String
    note: Option<String>

table Member:
    key id: Int
    email: String

table Board:
    key id: Int
    owner: String
    title: String

table Card:
    key id: Int
    board: Int
    title: String

table Job:
    key job: Int
    owner: String
    paused: Bool

table Invoice:
    key id: Int
    issued: Instant
    total: Decimal

table ApiKey:
    key id: Int
    token_hash: Bytes
-->

## Declaring a table

A table declares fields with the same grammar as a `type`. The field
marked `key` identifies a row and must be `Int` or `String`. A table
without a key is a compile error, because rows could not be saved with a
revision check.

When no single field identifies a row, mark several; together they are
the key, in the order declared:

```corvid in database
table Edit:
    key proposal: String
    key shelf: Int
    title: String
```

`Edit.get("p1", 2)` takes one value per key field, in that order. Rows
may share a `proposal` or a `shelf` but not both, inserting a repeated
pair is a conflict, and queries come back in key order: by `proposal`,
then `shelf`. The table is created with `PRIMARY KEY (proposal, shelf)`.

### A key the table numbers

Most tables want a row number nobody has to think of. Mark the key
`numbered` and the table gives each new row the next one:

```corvid in database
table Card:
    key id: Int numbered
    title: String
    column: String

agent add_card(title: String) -> String:
    card = Card.add(title, "To do")
    return "Card " + card.id.to_string() + " added"
```

`Card.add(...)` takes the row's other fields, in the order declared, and
returns the stored row with its number and revision 1.

- **A number is never given twice,** not after a delete and not to two
  requests at once: the database assigns it in the statement that stores
  the row. Numbers may skip. A row refused for a
  [unique value](#unique-values) uses one up, as a sequence does in any
  database.
- **What `add` returns follows the table.** With no `unique` rule,
  nothing can refuse a new row, so `add` is the row. With one, it is
  `Result<Card, Conflict<Card>>`, whose conflict is only `Taken(holder)`.
  Adding a `unique` line later makes the compiler point at every `add`
  that must now say what happens when the value is taken.
- **One way to make a row.** On a numbered table `Card.insert(row)` is
  a compile error that says to write `Card.add(...)`, so a number chosen
  by hand can never run into the table's own. `Card.add` on a table that
  is not numbered is refused the same way.
- `Card(...)`, the row written out in full, still takes every field,
  `id` included. It is how a row already read is rebuilt, as in
  `Card { column: "Done", ..card }`.
- A field's `where` rule holds for a row that is added, as for any other.
- `numbered` is for the table's one key, an `Int`.

A replay returns the row the run was given, number included, and opens
no database. `add` is recorded as `table:Card.add`.

Not yet, each refused by name:

- a numbered key on PostgreSQL (it works on SQLite);
- a numbered table with [sealed columns](#sealed-columns);
- making a table that already exists numbered: the table is created
  with its key already `numbered`;
- bringing rows in with numbers they already have.

Every row also carries `revision: Int`, its last field, which the
database advances on each write. A table cannot declare a field named
`revision`. A row built in code may leave `revision` out, in the
positional form `Shelf(1, "ana", "Reading", None)` or the named form
`Shelf { shelf: 1, ... }`; it is then `0`, a row never stored.

Tables are private to the module that declares them. Another module
reaches the rows through an agent this module exports.

## Declaring the database

Where data lives is a decision the source states, so a `database` block
has no defaults:

| Setting | Meaning |
| --- | --- |
| `engine:` | `sqlite` or `postgres`. `mysql` is refused with a pointer to its roadmap slice until it runs. |
| `location:` | For SQLite, a path, `"library.sqlite"`, or `env("NAME")`, the environment variable that holds the path; a path is opened relative to the directory the program runs in. For Postgres, `env("NAME")` holding the connection string. |
| `tls:` | Postgres only: `required` or `disabled`. |
| `connections:` | Postgres only: how many connections the program may open, from 1 to 1000. |
| `encryption:` | Optional: `key(secret("NAME"))`, the data key that seals the database's `Secret` columns. See [Sealed columns](#sealed-columns). |

Leaving out a setting is a compile error that names it and its allowed
values.

A table lives in its module's `database` block, so most tables say
nothing about where they live. When a module declares more than one
database, each table names its own with `in`:

```corvid
database orders:
    engine: postgres
    location: env("ORDERS_DATABASE_URL")
    tls: required
    connections: 10

database analytics:
    engine: sqlite
    location: "analytics.sqlite"

table Order in orders:
    key id: Int
    total: Decimal

table PageView in analytics:
    key id: Int
    path: String
```

A table without `in` in a module with several databases is a compile
error that names them, and so is a table in a module with none.

### One database, many modules

An application has one database and many modules. Declare the database
once as `public database` and import it where tables live:

```corvid-fragment
# storage.cor
public database library:
    engine: postgres
    location: env("LIBRARY_DATABASE_URL")
    tls: required
    connections: 10

# shelves.cor
import "./storage" use library

table Shelf in library:
    key shelf: Int
    title: String

public agent rename(shelf: Int, title: String) -> Result<Shelf, String>:
    ...
```

Every module's tables in `library` are one database:

- An `atomic:` block may call agents in other modules, and their writes
  join the block's transaction. Each one is checked in its own module, so
  an imported agent that calls a tool is refused inside the block, by
  name.
- `corvid migrate plan src/main.cor` plans every table of the program,
  from every module, in one migration history, with the indexes their
  queries need. Two modules declaring a table of the same name is an
  error, because a database stores one table under each name.
- Tables stay private: other modules reach the rows only through the
  agents a table's module exports. Sharing the database shares where rows
  live, not access to them.

### Postgres

```corvid
database library:
    engine: postgres
    location: env("LIBRARY_DATABASE_URL")
    tls: required
    connections: 10
```

A Postgres `location` is the environment variable that holds the
connection string, such as `postgres://app@db.example.com/library`; a
string written in source is a compile error, because a connection
string usually holds a password. `tls:` is required:

| `tls:` | Connection |
| --- | --- |
| `required` | Encrypted, and the server's certificate must verify against the standard web roots; a server whose certificate does not verify is refused. |
| `disabled` | Not encrypted, for a database on the same machine or a private network. |

`connections:` is required too: how many connections the program may
open to the database, from 1 to 1000. A managed Postgres caps its
connections, so going over is an outage, and how many to use is a
decision about cost and capacity, not a default. Every table operation
borrows a connection for its one statement and returns it, and an
`atomic:` block holds one until it ends. When all are in use, the next
operation or block waits its turn rather than opening another, so a
burst of agents queues in the program instead of failing at the
database. A connection the server closed is replaced on the next borrow.
[Choosing a Postgres pool size](../guides/performance.md#choosing-a-postgres-pool-size)
shows what each size buys under concurrent agents.

A SQLite database is a file, so a SQLite block refuses `tls:` and
`connections:`; Corvid opens the file as needed and queues its writers.

Every operation, query, conflict and replay behaves the same on both
engines; only the SQL differs. A program moves from SQLite to Postgres by
changing its `database` block, with no change to the code that reads and
writes rows. Migrations are planned and applied as on SQLite; see
[Migrations](#migrations).

## Operations

Each table offers these operations on single rows as methods; [queries](#queries)
read many rows.

| Call | Result |
| --- | --- |
| `Shelf.get(key)` | `Option<Shelf>` |
| `Shelf.insert(row)` | `Result<Shelf, Conflict<Shelf>>`. `Ok` holds the stored row, with revision 1. Its conflict is only `Taken(holder)`: the row with that key or one of its [unique values](#unique-values). |
| `Card.add(fields...)` | On a table whose key is [`numbered`](#a-key-the-table-numbers): the stored row, with the number the table gave it, or a `Result` when the table declares `unique` values. |
| `Shelf.save(row)` | `Result<Shelf, Conflict<Shelf>>`. It writes only if the stored row still has `row.revision`. `Ok` holds the stored row with its new revision. Its conflict is `Changed(current)` or `Deleted`, and also `Taken(holder)` when the table declares [unique values](#unique-values). |
| `Shelf.delete(row)` | `Result<Shelf, Conflict<Shelf>>`, checked like `save`. `Ok` holds the deleted row. Its conflict is `Changed(current)` or `Deleted`. |

There is no unchecked overwrite. A row read from the database carries
its revision, and editing it with `Shelf { title: t, ..shelf }` keeps
that revision. To check the revision a person saw instead, write it:
`Shelf { title: t, revision: seen, ..shelf }`.

```corvid in library
agent rename(shelf_id: Int, title: String) -> String:
    return match Shelf.get(shelf_id):
        None -> "there is no such shelf"
        Some(shelf) -> store(Shelf { title: title, ..shelf })

agent store(renamed: Shelf) -> String:
    return match Shelf.save(renamed):
        Ok(saved) -> "saved revision " + saved.revision.to_string()
        Err(Changed(current)) -> "someone else changed the shelf first"
        Err(Deleted) -> "the shelf was removed"
```

### Conflicts

`Conflict<Row>` names why a write did not happen, one case per reason:

| Case | Meaning |
| --- | --- |
| `Changed(current)` | The row changed since it was read; `current` is the row now. |
| `Deleted` | The row is gone. |
| `Taken(holder)` | Another row holds its key or one of its unique values. |

```corvid in library
agent explain(conflict: Conflict<Member>) -> String:
    return match conflict:
        Changed(current) -> "someone else edited this member first"
        Deleted -> "this member was removed"
        Taken(holder) -> holder.email + " already has that value"
```

A `match` covers the cases the value can be. Each operation returns
only the conflicts it can produce, so a match on an `insert` is complete
with `Taken` alone, and one on a `save` needs `Taken` only when the table
has `unique` values:

```corvid in library
agent join(member: Member) -> String:
    return match Member.insert(member):
        Ok(stored) -> "welcome"
        Err(Taken(holder)) -> "that email is already a member"
```

A written `Conflict<Row>` can be any of the three, so a function taking
one needs all three arms, or `_`, and the conflict of any operation can
be passed to it. An arm naming a case the value can never be, such as
`Err(Changed(_))` on an `insert`, is a compile error, because it could
never run. Code can
build each case, `Changed(row)`, `Deleted` and `Taken(row)`, so a test
or a fake store returns the same value a table does. A conflict crosses
JSON as a sum type: `{"tag": "variant", "type": "Conflict", "variant":
"Taken", "fields": [holder]}`. The generated clients name it too: a
union of the three cases in TypeScript, `Conflict[Row]` with
`Conflict.Taken(holder)` in Python, and `CorvidConflict<Row>` in Swift
and Kotlin.

The trace records which case each write returned, so a replay returns
the same case. [Why one conflict type](../proposals/write-conflicts.md).

## Atomic writes

An `atomic:` block's table writes commit together when the block reaches
its end. If the block is left through an error, every write in it is
undone: a `?` that passes an error out of it, or a runtime failure such
as a division by zero.

```corvid in library
agent move_title(from: Shelf, to: Shelf) -> Result<String, Conflict<Shelf>>:
    atomic:
        cleared = Shelf.save(Shelf { title: "", ..from })?
        filled = Shelf.save(Shelf { title: from.title, ..to })?
    return Ok(filled.title)
```

If `to` changed since it was read, its save is a conflict, the `?` passes
the conflict out, and `from` keeps its title. A conflict is still an
ordinary value, so a block can also record it and carry on, keeping the
other writes:

```corvid-fragment
atomic:
    outcome = Shelf.save(edited)
    Review.save(Review { outcome: describe(outcome), ..review })
```

The checker keeps a block to what the database can undo. Inside one:

| Refused | Why |
| --- | --- |
| A tool, prompt, Python or imported call, `ask` or `choose` | The database cannot undo it. Do it before or after the block. |
| `approve`, `yield`, `parallel:` | The same. |
| `return`, or a `break` or `continue` that leaves the block | It would leave without saying whether to keep the writes. Finish the block, then leave. A `break` inside a loop of its own within the block is fine. |
| Another `atomic:` block | Its writes already commit together. |
| Tables in more than one database | A transaction cannot span databases. |

An agent called inside a block runs inside its transaction, so the same
rules apply to that agent's body, and its table operations join the
block's transaction.

Each block runs on its own connection, so no other agent's writes land
inside it. On SQLite a block also holds the file's writer turn from start
to finish: other writers wait their turn instead of deadlocking against
the open transaction. On Postgres the block runs at Postgres's default
isolation, read committed; each write is still compare-and-set on its
row's revision, so no write is lost. The trace records each block's
start and how it ended, as `table:<database>.begin`, `.commit` or
`.rollback`, and a replay serves them from the trace.

## Queries

A query starts with `Shelf.where(s -> condition)` or `Shelf.all()`,
then may add `.order_by(s -> s.column)`, `.descending()` and
`.take(n)`, in that order. The whole chain is one expression of type
`List<Shelf>`, and it runs as one database query: the rows are filtered,
sorted and limited in the database, not in the program.

```corvid in library
agent recent(owner: String, count: Int) -> List<Shelf>:
    return Shelf.where(s -> s.owner == owner and s.note != None).order_by(s -> s.title).descending().take(count)
```

A `where` condition may use:

| Form | Example |
| --- | --- |
| A comparison of a column with a value | `s.owner == owner`, `s.shelf >= 10`, `3 < s.shelf` |
| A missing value | `s.note == None`, `s.note != None` |
| A string test on a column | `s.title.contains(word)`, `s.title.starts_with("A")`, `s.title.ends_with(suffix)` |
| A `Bool` column | `s.archived` |
| `and`, `or`, `not`, `true`, `false` | `not s.archived or s.shelf == 1` |
| A column holding one of a list | `owners.contains(s.owner)`, `[1, 3].contains(s.shelf)` |

The string tests compare letters exactly as written: a search for
`eliot` does not find `Eliot`. A test that ignores case is not built yet.
Until it is, store a second column holding the text in lower case
(`title.to_lower()`) and search that.

`values.contains(s.column)` runs as `column IN (...)` with each value
bound, and keeps exactly the rows the same test keeps in Corvid: a `None`
in the list matches a missing value, an empty list keeps nothing, and a
`Decimal` matches by value. The list is computed by the agent before the
query runs. A list holds at most 10,000 values; a larger one stops the run
with its reason.

To filter by another table, use its query's keys directly:

```corvid in library
agent my_cards(owner: String) -> List<Card>:
    return Card.where(c -> Board.where(b -> b.owner == owner).keys().contains(c.board))
```

`keys()` ends a query with its rows' keys, in key order, for a table keyed
by one column. Inside a `where` on a table in the same database, it runs
as an inner query in the same statement, `board IN (SELECT board FROM
Board WHERE ...)`, so both tables are read at one moment, the keys never
leave the database, and there is no limit on how many there are. A table
in another database is read first, as a list. The inner query cannot read
the outer row.

`by_key()` ends a query with a `Map` from each matching row's key to the
row, in key order, for a table keyed by one column. A program that shows
each card with its board reads two queries instead of one per card:

```corvid in library
agent card_titles() -> String:
    boards = Board.all().by_key()
    out = ""
    for card in Card.where(c -> boards.keys().contains(c.board)):
        out = out + card.title + " on " + match boards[card.board]:
            Some(board) -> board.title
            None -> "no board"
    return out
```

A `live` query may filter by another table's keys, or by a list built from
literals, `path`, `actor` and table queries. It then follows every table
its query reads: giving a board to a person brings that board's cards into
their live list, though no card was written. A write to the delivered
table is re-checked row by row, as always. A write to another table it
reads re-runs the query and sends a snapshot when rows leave, because those
rows were not written and have no removal revision of their own. A list
that calls an agent, tool, prompt or function by name is refused in `live`,
because the server cannot see what the call reads.

The value on the other side of a comparison is computed by the agent
before the query runs, so it may use the agent's variables and calls but
not the row. Anything else is a compile error that says which part the
database cannot run: comparing two columns, calling a function on a
column, or comparing a column stored as JSON. A choice of plain options
(`Food`, `Travel`) is the exception: it is stored as JSON, but each option
has exactly one stored text, so `==`, `!=` and `contains` on it are exact
and run in the database. A type with an option that carries a value
(`Card(number: String)`) is refused, and so is an `Option` of a choice for now
(planned). `order_by` reads exactly
one column whose type has an order and that is not stored as JSON, and `take` takes an `Int`; a negative count stops the run
with its reason.

Results always come back in a defined order. With `order_by`, rows with
equal values keep key order; without it, rows come back in key order.
`None` sorts before any value, so it comes last under `descending`. Every value is bound as a parameter, and
`==` matches missing values, so `s.note == None` finds the rows with no
note.

A query uses `db_egress_read`, like `Shelf.get`, so calcs and
`@deterministic` agents cannot run one.

### Counts, totals and extremes

A query may end in one stage that reduces its rows to one value, run by
the database instead of reading every row:

| Stage | Type | For no rows |
| --- | --- | --- |
| `.count()` | `Int` | `0` |
| `.sum(s -> s.column)` | the column's type: `Int`, `Decimal` or `Duration` | `0` |
| `.min(s -> s.column)`, `.max(...)` | `Option` of the column's type | `None` |
| `.count_by(s -> s.key)` | `Map<K, Int>` | an empty map |
| `.sum_by(s -> s.key, s -> s.column)` | `Map<K, T>`, `T` as for `sum` | an empty map |

`count_by` and `sum_by` group the rows by a column and give one entry per
value that has rows, in the column's order, so `m[k]` is `None` for a key
with none. A group's total follows the rules of `sum`. The key column
must be one the database compares as Corvid does: not one stored as JSON
(except a choice of plain options, which groups one entry per option that
has rows), and not a `Float`, whose values do not compare exactly. `Decimal` keys
group by value, so `1.0` and `1.00` are one key.

```corvid in library
agent shelf_summary(owner: String) -> String:
    count = Shelf.where(s -> s.owner == owner).count()
    return match Shelf.where(s -> s.owner == owner).max(s -> s.shelf):
        Some(top) -> count.to_string() + " shelves, up to " + top.to_string()
        None -> "no shelves"
```

- An `Int` total that does not fit in 64 bits stops the run with its
  reason, as `+` does, never a wrapped or rounded number.
- A `Decimal` or `Duration` total is exact: the column's values are read
  and added with Corvid's own `+`, because SQLite stores both as text.
- `sum` of a `Float` column is a compile error, because a float total
  depends on the order the rows are added. Store an exact total as a
  `Decimal`.
- `min` and `max` compare values as `order_by` does, so `9.50` is less
  than `10.0`, and they skip missing values. A column `order_by` refuses
  is refused here too.
- `order_by`, `descending` and `take` cannot change an aggregate, so a
  chain with one is a compile error that says to remove them.
- There is no `average`, because dividing needs a rounding decision.
  Divide `sum` by `count` with the rounding you choose.
- A `live` declaration delivers rows, so its query cannot end in one. A
  live count is planned in [aggregates and joins](../proposals/query-aggregates-and-joins.md).

A recorded run replays each aggregate from the trace, as it replays a
query.

### Search by meaning

A table with an [embedding](../proposals/embedding-types.md) column is
searched by closeness with `nearest`: give it the function that reads
the column and an embedding of the same model.

```corvid-fragment
table Passage:
    key id: String
    topic: String
    text: String
    meaning: Embedding<text_small>

agent closest(question: String) -> List<Ranked<Passage>>:
    return Passage.nearest(p -> p.meaning, text_small.embed(question)).take(5)

agent closest_in(topic: String, question: String) -> List<Ranked<Passage>>:
    return Passage.where(p -> p.topic == topic).nearest(p -> p.meaning, text_small.embed(question)).take(5)
```

- Each result is a `Ranked<Passage>`: the row as `item`, and its cosine
  similarity to the question as `score`, from -1 to 1, best first. Keep
  only strong matches with an ordinary filter, `found.filter(r -> r.score >= 0.8)`.
- `nearest` takes the place of `order_by`: `.where(...)` may come before
  it and `.take(n)` after it. A count or a sum after it is a compile error.
- An embedding from another model is a compile error, even of the same
  dimension, because its numbers mean something else.
- The search is exact: every row the `where` keeps is scored. Rows with
  equal scores keep key order, so a run and its replay rank alike. A row
  whose `Option<Embedding<m>>` is not made yet is not a candidate.
- A stored vector carries the identity of the model that made it. On
  SQLite the ranking checks every candidate's identity against the
  search's, and on PostgreSQL the column records its model, so a search
  over vectors another model made is refused by name rather than ranked
  as if comparable, even in rows it does not return.
- `corvid migrate plan` records the model each embedding column is made
  for, in a `corvid_embedding_models` table its migrations write. A model
  changed under the same declared name, even at the same length, is
  refused when planning, before any migration is written or any row is
  read: add a new column, embed the text into it, then retire the old
  one. A `renamed from` keeps the record.
- A page receives each result as `{"item": ..., "score": ...}`. The
  row's embedding fields are left out, as the application contract
  describes the row: a vector never leaves the server.

#### Keywords and meaning together

A keyword condition and a ranking by meaning are one query: the `where`
keeps the rows that mention the word, and `nearest` ranks those by
closeness, both run by the database. A reranker can then reorder the best
of them by how well each answers the question:

```corvid-fragment
agent search(word: String, question: String) -> List<Ranked<Passage>>:
    found = Passage.where(p -> p.text.contains(word)).nearest(p -> p.meaning, text_small.embed(question)).take(20)
    return ranker.rerank(question, found, p -> p.text)
```

#### A table of retrieved knowledge

A table that holds retrieved knowledge says so with `grounded`, and
every row read from it is `Grounded`, with the row itself as the source:
a `nearest` search, a `where` or `all` query, a `get`, and the rows of a
`by_key` map:

```corvid-fragment
table Chunk grounded:
    key id: String
    source: String
    text: String
    meaning: Embedding<text_small>

agent closest(question: String) -> List<Grounded<Ranked<Chunk>>>:
    return Chunk.nearest(c -> c.meaning, text_small.embed(question)).take(5)

prompt answer(question: String, found: List<Grounded<Ranked<Chunk>>>) -> Grounded<String>:
    cites found strictly
    "Answer {question} from {found}"

agent by_keyword(word: String) -> List<Grounded<Chunk>>:
    return Chunk.where(c -> c.source == word).take(10)

agent one(id: String) -> Option<Grounded<Chunk>>:
    return Chunk.get(id)
```

- Each source is the row, named by its table and key as a page names
  it: `Chunk["doc-1@0"]`. Two rows with the same `source` text are
  still two sources.
- A page receives each result as `{"value": {"item": ..., "score": ...},
  "sources": [...]}`: the shape every grounded value has, around the
  shape every search result has.
- `cites found strictly` refuses an answer that quotes none of the
  results' text. An answer built from them is `Grounded`, carrying the
  rows it came from.
- `grounded` is declared, never inferred: a table of the program's own
  records is not retrieved knowledge. With a database named, it is
  `table Chunk grounded in library:`. A grounded table needs no
  embedding column: knowledge looked up by keyword alone is grounded
  too.
- A field of a grounded row is grounded by the row, so `row.text` can
  be cited on its own, and a search by meaning and a keyword lookup
  can be put together with the sources of both.
- A count, a sum, a least or greatest value and a list of keys quote no
  row, so they are plain values.
- Code that maintains the table reads as before. In ordinary code a
  grounded row or field is used as a plain one (`log(row.source)`,
  `Chunk { source: new, ..row }`), and `insert`, `save` and `delete`
  take a grounded row where they take a row, since the row is its own
  source. They return the program's own row, which is plain. An agent
  marked `@grounded_pure` must keep the sources or drop them
  explicitly.
- A route or action that returns such a read as `List<Grounded<Chunk>>`
  sends each row as `{"value": {...}, "sources": [...]}`; declared as
  `List<Chunk>`, it sends plain rows, as before.

Narrowed for now:
- **Exact unless `searched approximately` says otherwise.** Both engines
  rank exactly by default. On PostgreSQL the column is
  pgvector's `vector(<dimension>)`. Its migration begins with
  `CREATE EXTENSION IF NOT EXISTS vector`, so a database without pgvector
  says so when the migration runs. The column's model is recorded in its
  comment and checked when the program first uses the table, so a column
  made for another model is refused before any search. PostgreSQL ranks
  the rows itself, with the `where` and the `take` in the same query, so
  only the best rows come back; each score is then computed by Corvid, by
  the same formula as on SQLite, so a page shows the same number on either
  engine.
- **`searched approximately` makes a large table fast.** On PostgreSQL,
  `meaning: Embedding<text_small> searched approximately` has
  `corvid migrate plan` build pgvector's HNSW index on the column with
  cosine distance, and PostgreSQL searches through it. It can return
  different rows from an exact search at the margin, which is why it is
  written in the source, never chosen for you. Removing the words drops
  the index. On SQLite there is no such index, so it is a compile error
  (`E0257`) rather than a search that is quietly exact.
- **The database ranks on both engines.** SQLite ranks through a cosine
  function Corvid registers on every connection, keeping only the best
  `take` rows while it sorts; PostgreSQL ranks with pgvector. Either way
  only the best rows are read into the program. A search over every row
  still scores every row: on PostgreSQL, `searched approximately` serves
  millions of rows.
- **No live view of a search yet.** A `live` view of a table with an
  embedding column works, and its rows are sent without the vector, as a
  route sends them. A live ranking by closeness, re-scored as rows change,
  is planned.

## Unique values

A `unique` line names columns no two rows may share: `unique email` for
one column, `unique tenant, slug` for columns that must not repeat
together, so two tenants can each have a page called `home`. Each line
is its own rule.

```corvid in database
table Member:
    key id: Int
    email: String
    nickname: Option<String>
    unique email
    unique nickname
```

A write that would repeat a value is a conflict, returned as a value
like any other:

| Call | When another row holds the value |
| --- | --- |
| `Member.insert(row)` | `Err(Taken(holder))`: the row that has it, as for a repeated key. |
| `Member.save(row)` | `Err(Taken(holder))`, and nothing is written. A row that changed since it was read is `Err(Changed(current))` instead. |

A missing value never conflicts, so many members may have no nickname.
Each rule is a unique index that `corvid migrate plan` creates and drops
with the line (`Member_unique_email`), and it also serves lookups by those
columns. Adding a `unique` line to a table whose rows already repeat the
value makes `corvid migrate up` fail and name the index, rather than
choose which row to keep: change or remove the repeated rows first. The
key's columns are unique already, so a line that restates them is a
compile error, as is one naming a JSON-stored column other than a choice
of plain options.

## Indexes

You never write an index. A table is private to its module, so the
compiler sees every query the table gets, and `corvid migrate plan`
creates the index each query needs: the columns the condition requires
to be equal (joined by `and` at the top of the condition), in
declaration order, then the column it orders by, or else the column it
compares with `<`, `<=`, `>` or `>=`.

```corvid in library
agent latest(owner: String) -> List<Job>:
    return Job.where(j -> j.owner == owner and not j.paused).order_by(j -> j.job).descending().take(1)
```

plans

```sql
-- `Job`: index (owner, job) for the queries in `latest`.
CREATE INDEX IF NOT EXISTS "Job_by_owner_job" ON "Job" ("owner", "job");
```

A query the key serves needs no index, and an index whose columns lead a
longer one's is served by the longer one. When a query changes, the next
plan replaces its index; when no query needs an index Corvid made, the
plan drops it. Corvid names its indexes `Table_by_columns` and touches
no other index, so an index a database administrator adds by hand
stays. Conditions under `or` or `not` are filtered by the database
without an index of their own.

## Effects and determinism

`Shelf.get` uses the built-in `db_egress_read` effect, and `insert`,
`save` and `delete` use `db_egress_write`, the effects `std.db` uses.
A calc cannot call a table operation, and neither can a
`@deterministic` agent. Table operations run through the same database
handles as `std.db`, so they share its one-writer-per-file lock and its
parameter-only binding.

A query returns at most its `take` count of rows, so a `@budget` agent
that loops over `Member.all().take(3)` is charged three times the loop's
body. The count may be a refined field, `take(search.limit)` with `limit:
Int where between(1, 50)`, which charges fifty times: every value of a
refined field holds its refinement, so the maximum is a real bound. The
count may also be a refined parameter the body never reassigns,
`take(limit)` with `limit: Int where between(1, 50)`, and the same
bounds apply to a `for` loop over `range(start, end)`, charged at the
largest end less the smallest start. A loop over a query whose count has
no such bound has none the compiler can prove, and the budget check
warns rather than guessing.

## Replay

Each table operation is recorded in the trace as a call named
`table:<Table>.<op>`, with its argument and its outcome; a query is
recorded as `table:<Table>.query` with its SQL, its parameters and the
rows it returned. A replay serves
every operation from the trace: reads return the recorded rows and
writes return the recorded outcomes, and the database is never opened.
A replayed run whose table operations differ from the recording stops
with a divergence naming the operation.

## Storage

| Field type | SQLite column | Postgres column |
| --- | --- | --- |
| `Int` | `INTEGER` | `bigint` |
| `Float` | `REAL` | `double precision` |
| `String` | `TEXT` | `text` |
| `Bool` | `BOOLEAN`, 0 or 1 | `boolean` |
| `Option<T>` | `T`'s column, nullable | `T`'s column, nullable |
| `Decimal` | `DECIMAL TEXT COLLATE corvid_decimal`: its exact text, compared by value | `corvid_decimal`, a `numeric` domain |
| `Duration` | `DURATION TEXT COLLATE corvid_duration`: its count of nanoseconds, compared by value | `corvid_duration`, a `numeric(39, 0)` domain |
| `Instant` | `INSTANT TEXT`: UTC with all nine fractional digits, which sorts in time order | `corvid_instant`, a byte-ordered `text` domain that checks the form |
| `ZonedTime` | `ZONED TIME TEXT`: the instant and the zone, `2026-03-29T01:30:00.000000000Z[Europe/Berlin]` | `corvid_zoned_time`, a byte-ordered `text` domain |
| `TimeZone`, `Currency`, `Locale` | `TIME ZONE TEXT`, `CURRENCY TEXT`, `LOCALE TEXT`: the canonical name | `corvid_time_zone`, `corvid_currency`, `corvid_locale`, byte-ordered `text` domains |
| `Bytes` | `BLOB`: the bytes themselves | `bytea` |
| `Option<Option<T>>`, records, lists, maps, sums | `JSON TEXT` holding the value's public JSON | `jsonb` holding the value's public JSON |

The table is named as declared, and columns as the fields are named.
Each kind of field has its own column type, so the stored schema records
how every column is stored and the migration planner can see a change
from `Int` to `Bool`, from `String` to a list or from `String` to
`Decimal`. Every text column keeps SQLite's text handling, so text such
as `5` is never read back as a number.

### Money and time

A `Decimal`, `Duration`, `Instant`, `ZonedTime`, `TimeZone`, `Currency`
or `Locale` field is a column the database compares exactly as Corvid
does, so a query on it means what the same comparison means in the
agent:

```corvid in library
agent large_recent(since: Instant) -> List<Invoice>:
    return Invoice.where(i -> i.issued >= since and i.total > 1000.00).order_by(i -> i.total).descending()
```

- `i.total == 10` matches a stored `10.0`, and `9.50` sorts before
  `10.0`. The stored text keeps its scale, so `19.90` reads back as
  `19.90`.
- Instants compare on the timeline to the nanosecond, whatever offset
  they were written with, and read back in UTC.
- `ZonedTime`, `TimeZone`, `Currency` and `Locale` compare only by
  equality, as in Corvid, so `order_by` on one is a compile error. Order
  zoned times by an `Instant` column instead.
- Inside a record, list or other JSON-stored column these types are
  their exact JSON text; the database does not compare inside it.

Decimal and duration columns compare through two SQLite collations,
`corvid_decimal` and `corvid_duration`, which Corvid registers on every
connection it opens, `corvid migrate` included. Another tool that opens
the file still reads every value, but SQLite refuses to compare, sort or
index those two columns there ("no such collation sequence") rather than
compare their text. Instant columns need no collation and sort correctly
in any SQLite tool.

On Postgres each of these types is declared with a domain of its own,
so the stored schema says which Corvid type a column holds. A decimal is
`numeric`, which is exact at any scale, and a duration is its nanosecond
count as `numeric`; the text forms compare in byte order, so a locale's
sorting rules never reorder instants. The migration that first needs a
domain creates it, and running that statement again does nothing. Other
tools can read these columns as ordinary numbers and text.
### Binary values

A `Bytes` field is stored as the bytes themselves, on both engines, and
reads back exactly. A query can find a row by one, which is how a
program looks up an API key by its token's hash:

```corvid in library
agent owner_of(token: String) -> List<ApiKey>:
    digest = token.utf8().sha256()
    return ApiKey.where(k -> k.token_hash == digest)
```

`Bytes` has no order, so `order_by` on one is a compile error. In Corvid
code, `==` on two `Bytes` takes the same time whatever they hold; a
database lookup does not, which is harmless for a hash of a random token
and is why a lookup compares a hash, never the secret itself. A raw
`std.db` query still reports a binary cell as `<blob:redacted>`, so the
bytes reach an agent only through a table's declared type. A recorded
run keeps them in the trace as base64url text.

### Sealed columns

A column that holds something to use again, such as a customer's API key
for another service, is declared `Secret` or `Option<Secret>`. It is
allowed only in a database that names a data key:

```corvid
database billing:
    engine: postgres
    location: env("BILLING_DATABASE_URL")
    tls: required
    connections: 10
    encryption: key(secret("BILLING_DATA_KEY"))

table Customer:
    key id: Int
    name: String
    stripe_key: Secret
```

The key is 32 random bytes in base64; `corvid keys new` prints one.
Each value is sealed with authenticated encryption bound to its table,
column and row, so the database and a recorded trace hold only
ciphertext, and a value copied to another row does not open. A sealed
column cannot be compared, ordered, grouped, made `unique` or sent by a
`live` route: the database holds ciphertext, so it could not answer
honestly. `corvid serve` reads every declared key at start and stops,
naming the secret, if one is missing or not 32 bytes. A replay needs the
key too.

**Rotating the key.** Name the new key as the current one and the old
one as `previous:`:

```corvid-fragment
    encryption: key(secret("BILLING_DATA_KEY_2027"), previous: secret("BILLING_DATA_KEY"))
```

Rows sealed under either key read; every write seals under the current
key. Each sealed value names its key by id, so a read picks the right
key without trying both, and a value under a key the program does not
hold is refused with that key's id, never read as missing. One
`previous:` key at a time: a third key is a compile error.

A read never rewrites a row. To move the rows still under the old key,
deploy the rotated program everywhere it runs, then:

```sh
corvid migrate rekey app.cor --dry-run   # how many rows are still under the previous key
corvid migrate rekey app.cor             # seal them again under the current key
```

The database finds those rows itself, by the key id each sealed value
starts with, and the command saves them again in batches of 500
(`--batch`). Each save checks the row's revision, so a row another writer
saved meanwhile is left alone: that write already sealed it under the
current key. A rekey that stops part way leaves every row readable, and
running it again carries on. When it reports every row of the database
under its current key, remove `previous:`.

## Migrations

```sh
corvid migrate plan src/main.cor     # writes migrations/NNN_create_<tables>.sql or NNN_change_<tables>.sql
corvid migrate up --database library.sqlite
```

`corvid migrate plan` applies the existing migrations in `migrations/`
to an empty database, compares what that leaves with the
declared tables, and writes one new migration that brings the stored
tables to the declarations. It runs the new migration on that database
before writing it, so a plan that would fail is never written. Review
it, then apply it with `corvid migrate up`, passing the database the
`location` names. `migrate up` runs each migration in one transaction,
so a migration that fails changes nothing. A program that uses a table
no migration created fails with a message naming these commands.

`corvid serve` checks before it listens. It asks each database whether
it holds every table the program declares, its own and those of the
modules it imports, and refuses to start when one is missing:

```text
error: `corvid serve` did not start: table `Ticket` of database `desk` does not exist yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
database `desk` is the file `/home/ana/desk/desk.sqlite`: its location `desk.sqlite` is read from the directory the program was started in, `/home/ana/desk`
```

A relative SQLite `location` is read from the directory the program is
started in, so the refusal's last line names the file it opened. When
there is no file there, it says so, with both ways out: start from the
directory that holds the database, or make it from the project's directory
with `corvid migrate up --database` and the path it names. A table never makes its database's file: only `corvid migrate
up` does, so a server started in the wrong directory leaves nothing
behind. A built server says the same, under its own name.

A database that cannot be reached at that moment does not stop the
start, because nothing is known about its tables: it is named in a
warning, and each request that uses it fails with the database named
until it can be reached. The live check also names missing columns.

For a SQLite program, `migrate status`, `migrate up` and `serve` also
compare the declarations with the result of replaying the migration
files in memory. Changing `Ticket.customer` from `String` to `Int` can
leave the same column name in place. These commands give the planner's
reason for refusing that conversion. Add a new column, fill it from the
old one after checking the values, then retire the old column.

The check includes indexes and embedding models. It writes no files.
When a change has no migration, status and up exit 1. Up first applies
pending files, and those changes stay applied. Serve looks in
`migrations/` under the working directory and stops before listening.
With `--database` alone there is no program to compare.

A database changed by hand after its migrations ran is caught at start.
`serve`, `jobs run`, a built server and a built job runner compare each
stored table with its declaration, on SQLite and Postgres, and refuse
with what is stored and what is declared:

```text
error: `corvid serve` did not start: database `desk` is not stored as declared: table `Note`: column `text` is stored as an optional `String`; the program declares `String`; the database was changed outside its migrations: put it back as they made it, or, if the change should stay, declare it and run `corvid migrate plan`
```

For Postgres only `plan` replays the files, because the other commands
have no scratch database. Instead, once every migration is applied,
`up` and `status` compare the live database with the declarations, and
exit 1 naming what no migration makes. Status skips the comparison
while migrations are pending, since they may make it.

On SQLite the planner's database is in memory. On Postgres it is a scratch
database you name, and `migrate up` reads the database from the program:

```sh
corvid migrate plan src/main.cor --scratch SCRATCH_DATABASE_URL
corvid migrate up --program src/main.cor
```

`--scratch` names the environment variable holding an empty database's
connection string. The planner refuses a database that holds any table,
so it can never be pointed at real data, and it applies the migrations
inside a transaction it rolls back, so the scratch database ends empty.
`--program` connects to the database the program's `database` block
declares, with its `tls:` policy, so the connection string never appears
on the command line; `migrate status` and `migrate down` take it too.
A migration may not begin or end a transaction itself: one containing
`BEGIN`, `COMMIT` or `ROLLBACK` is refused before it runs, because each
migration runs in the runner's own transaction. Planning and migrating a
program whose tables live in more than one database is planned work.

The planner never guesses about data. A rename and a drop are declared
in the table:

```corvid in database
table Shelf:
    key shelf: Int
    name: String renamed from title
    note: Option<String>
    retired legacy_note, old_owner
```

| Declaration change | Migration |
| --- | --- |
| A new table | `CREATE TABLE` |
| `name: String renamed from title` | renames the stored column `title` to `name`, keeping its values |
| `retired legacy_note` | drops the stored column and its data |
| A new `Option<T>` field | adds the column; stored rows have `None` |
| `T` to `Option<T>`, `Option<T>` to `T`, `Int` to `Float` | rebuilds the table, copying every row; making a column required fails, changing nothing, while any row has no value |

Everything else is refused, naming the column and what to do instead:

- A stored column the table no longer declares, unless it is `retired`
  or named in a `renamed from`, because dropping it would lose data.
- A new field that is not an `Option`, because stored rows have no value
  for it. Add it as an `Option`, fill it, then make it required.
- A type change that does not convert every value exactly, such as
  `String` to `Int`. Add a new column, fill it from the old one, then
  retire the old one.
- A changed key. Create a new table.

`renamed from` and `retired` may stay in the source after their
migration has run; the planner does nothing for a name no longer stored.
A name in either clause cannot also be a declared field, and each stored
name appears in one clause. `retired` written without a colon is the
clause, so a table may still have a field named `retired: Bool`.

### Several databases

Each database keeps its own migration history. A program with one
database keeps it in `migrations/`. A program with several keeps each in
`migrations/<database>/`, and `corvid migrate plan src/main.cor` plans
each database's tables into its own folder. A database with no tables
counts when choosing the layout, even though it needs no migration.

```text
migrations/
  orders/001_create_order.sql
  analytics/001_create_pageview.sql
```

`corvid migrate up --program src/main.cor` applies each database's
history to that database, and `status` and `down` work the same way; a
`--state target/state.json` becomes `target/state.orders.json` and
`target/state.analytics.json`. When a program gains a second database,
the files already in `migrations/` belong to the first one. The planner
refuses to guess: it stops and asks you to move them into that
database's folder.

## Not yet

MySQL is not built yet, nor all of the native target. A built program
reads and writes a table's rows (`get`, `insert`, `add`, `save`, `delete`),
runs its queries and their totals, `atomic:` blocks and a `try` around a
table operation, seals and opens its `Secret` columns, stores and reads its
`Embedding` columns, and ranks a `nearest` search, as `corvid run` does. A
row either engine wrote is read by the other, and both engines rank through
one ranking, so a search gives the same rows, order and scores
([embedding columns in a built program](../proposals/embedding-columns-in-built-programs.md)).
Two things are refused by name and run on the interpreter: a `grounded`
table and a column holding a `Grounded` value.
The work is on the [backend and AI roadmap](../backend-ai-roadmap.md), and
the design is in [typed persistence](../proposals/typed-persistence.md).
