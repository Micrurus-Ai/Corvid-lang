# Tables

A program that keeps anything needs somewhere to keep it. In Corvid that is a `table`: a record type whose rows live in a database the program declares. You read and write rows as typed values. There is no SQL in the source and no mapping layer to configure.

This chapter builds one small program, creates its table, and runs it. The [tables reference](../reference/tables.md) covers everything else.

## Say where the data lives

A `database` block names the engine and the location. Neither has a default, because where data is kept is a decision the source should show.

```corvid-fragment
database library:
    engine: sqlite
    location: "library.sqlite"
```

SQLite keeps the database in one file, which suits a first program and many real ones. For Postgres, the location is an environment variable holding the connection string, and the block also states `tls:` and `connections:`. The code that reads and writes rows is the same on both.

## Declare a table

A table is written like a `type`, with one field marked `key`:

```corvid-fragment
table Shelf:
    key shelf: Int
    owner: String
    title: String where len_between(1, 80)
    note: Option<String>
```

- `key` is what identifies a row. A table without one is a compile error.
- `where len_between(1, 80)` is a rule every stored title satisfies. The same rule checks a form, a JSON request and an assistant's call that carries a `Shelf`.
- `Option<String>` is a column that may be empty.
- Every row also has a `revision: Int`, which the database advances on each write. You do not declare it.

Here the program chooses each shelf's number. When you would rather the table did, write `key id: Int numbered` and add rows with `Shelf.add(...)`, leaving the number out: see [a key the table numbers](../reference/tables.md#a-key-the-table-numbers).

## Read and write rows

Each table has four operations on one row:

| Call | Gives back |
| --- | --- |
| `Shelf.get(key)` | `Option<Shelf>`: the row, or `None` |
| `Shelf.insert(row)` | `Ok(stored)`, or `Err(Taken(holder))` when the key is in use |
| `Shelf.save(row)` | `Ok(saved)`, or `Err(Changed(current))` or `Err(Deleted)` |
| `Shelf.delete(row)` | `Ok(deleted)`, or the same two conflicts |

A write that cannot happen is a value, not an exception, and `match` makes you handle each case. `save` writes only if the row is still at the revision you read. If someone else changed it first, you get `Changed(current)` with the row as it is now, and nothing is overwritten.

Here is the whole program:

```corvid
database library:
    engine: sqlite
    location: "library.sqlite"

table Shelf:
    key shelf: Int
    owner: String
    title: String where len_between(1, 80)
    note: Option<String>

agent add(shelf: Int, owner: String, title: String) -> String:
    return match Shelf.insert(Shelf(shelf, owner, title, None)):
        Ok(stored) -> "added " + stored.title
        Err(Taken(holder)) -> "shelf " + holder.shelf.to_string() + " is already " + holder.title

agent rename(shelf: Int, title: String) -> String:
    return match Shelf.get(shelf):
        None -> "there is no such shelf"
        Some(found) -> store(Shelf { title: title, ..found })

agent store(renamed: Shelf) -> String:
    return match Shelf.save(renamed):
        Ok(saved) -> "saved revision " + saved.revision.to_string()
        Err(Changed(current)) -> "someone else changed the shelf first"
        Err(Deleted) -> "the shelf was removed"

agent shelves_of(owner: String) -> List<Shelf>:
    return Shelf.where(s -> s.owner == owner).order_by(s -> s.title).take(20)

agent main() -> String:
    first = add(1, "ana", "Reading")
    again = add(1, "ana", "Cooking")
    renamed = rename(1, "Read next")
    return first + "; " + again + "; " + renamed + "; " + shelves_of("ana").length().to_string() + " found"
```

`Shelf { title: title, ..found }` copies the row with one field changed. It keeps the revision that was read, which is what `save` checks.

### A value that breaks a column's rule

A row is held to its columns' rules where it is built. A title of 90 characters stops the run at `Shelf(shelf, owner, title, None)`, and nothing is stored: the program built the value, so the program is at fault, and a request that reaches that line is answered `500`.

When the value came from a person and the program only tidied it, answer the person instead. Ask the column's rule first:

```corvid
database library:
    engine: sqlite
    location: "library.sqlite"

table Shelf:
    key shelf: Int
    owner: String
    title: String where len_between(1, 80)
    note: Option<String>

action add_shelf(shelf: Int, title: String) -> Result<String, Refused> requires anyone:
    tidy = Shelf.title.check(title.trim())?
    return match Shelf.insert(Shelf(shelf, "ana", tidy, None)):
        Ok(stored) -> Ok("added " + stored.title)
        Err(Taken(holder)) -> Ok("shelf " + holder.shelf.to_string() + " is already " + holder.title)
```

`Shelf.title.check(value)` is `Ok(value)` when the rule takes the value and `Err(refused)` when it does not, and `?` hands the refusal back. An action that returns it answers `400` with the field, the rule and the sentence, in the shape a refused input has; a form a person posted comes back with the sentence beside the field. The rule is written once, on the column. More in [Types](05-types.md#ask-a-rule-before-storing).

Asking a rule runs the same on `corvid run`, on `corvid serve`, in a native build and on a built server.

## Ask for many rows

A query starts with `Shelf.where(...)` or `Shelf.all()`, and may add `.order_by(...)`, `.descending()` and `.take(n)`. The chain is one expression of type `List<Shelf>` and runs as one database query, so rows are filtered, sorted and limited in the database.

```corvid-fragment
Shelf.where(s -> s.owner == owner and s.note != None).order_by(s -> s.title).take(20)
```

The compiler reads every query, so it knows which indexes the table needs and writes them into the migration for you.

## Create the table

A table is declared in source and created by a migration. Save the program as `main.cor`, then:

```sh
corvid migrate plan main.cor
```

```text
plan: wrote migrations/001_create_shelf.sql for Shelf
```

On Postgres, add `--in-its-own-schema`: the planner works in your database, inside a schema it creates and removes again, and refuses a migration that would reach anything outside it. The [tables reference](../reference/tables.md#planning-on-postgres) says how, and how to plan against an empty database instead.

The file it wrote is plain SQL for you to read before anything runs:

```sql
-- Create `Shelf`.
CREATE TABLE "Shelf" (
    "shelf" INTEGER PRIMARY KEY NOT NULL,
    "owner" TEXT NOT NULL,
    "title" TEXT NOT NULL,
    "note" TEXT,
    "revision" INTEGER NOT NULL
);

-- `Shelf`: index (owner, title) for the queries in `shelves_of`.
CREATE INDEX IF NOT EXISTS "Shelf_by_owner_title" ON "Shelf" ("owner", "title");
```

Apply it to the database the program declares:

```sh
corvid migrate up --program main.cor
```

Inside a project made by `corvid new`, both commands need no arguments.

## Run it

```sh
corvid run main.cor
```

```text
added Reading; shelf 1 is already Reading; saved revision 2; 1 found
```

The second `add` did not overwrite the first: the key was taken, and the program was told which row holds it. Run it again and the first `add` is refused too, because the row is still there from the last run:

```text
shelf 1 is already Read next; shelf 1 is already Read next; saved revision 3; 1 found
```

## When the table changes

Change the declaration, then run `corvid migrate plan` again. It compares the declared tables with what the existing migrations create and writes the one migration that brings them level.

- A renamed column is declared, so its data moves with it: `name: String renamed from title`.
- A removed column is declared too: `retired legacy_note`.
- A column's type changes in steps, because the rows that exist hold values of the old type: add a column of the new type, fill it, then retire the old one. The reference shows each step: [Changing a column's type](../reference/tables.md#changing-a-columns-type).

Because rows are typed records, renaming a field reports every read of it at compile time, in every agent, route and view.

If you forget to migrate, the program does not start. `corvid run`, `corvid serve` and `corvid act` check each declared table against its database first, and say what is missing and the commands that add it:

```text
error: `corvid run` did not start: table `Shelf` of database `library` has no column `shelved_on` yet; run `corvid migrate plan`, review the migration it writes, then `corvid migrate up`
```

They stop for four things: a table that is not there, a column that is not there, a column stored as another type than the one declared, and an index that a `unique` line or one of your queries needs. So adding a query can ask for a migration too: Corvid works out which index the query needs, and `corvid migrate plan` writes it. Nothing of the program has run when they stop. The check covers every table the program declares, whether or not this run would use it.

A test is not stopped: `corvid test` gives each test its own database, made from the declarations.

A program built with `corvid build` makes the same check when it starts, before its entry agent runs, and refuses in the same words under its own name, as in `` `main` did not start: … ``. It reads `migrations/` beside it at each start, so a migration applied after the build counts. A library built with `--target=cdylib` makes the check at its first call: until its tables are migrated, each call returns the refusal to its host and its agent does not run.

## Several writes that must happen together

Put them in an `atomic:` block. They commit together when the block ends, and if an error leaves the block, all of them are undone.

```corvid-fragment
agent move_title(from: Shelf, to: Shelf) -> Result<String, Conflict<Shelf>>:
    atomic:
        cleared = Shelf.save(Shelf { title: "moved", ..from })?
        filled = Shelf.save(Shelf { title: from.title, ..to })?
    return Ok(filled.title)
```

## Where to go next

- The [tables reference](../reference/tables.md): keys of several columns, `unique` values, Postgres, aggregates, sealed `Secret` columns, embeddings and nearest-row search.
- [Browser views](19-browser-views.md): a form made from a table's type, validated by its rules.
- [Replay](17-replay.md): a recorded run replays its table operations without opening the database.
