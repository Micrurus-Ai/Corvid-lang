# A key the table numbers

Market readiness, item 97. Found by the first AI tester on 2026-12-11, and present in the README's own example.

## The problem

Almost every table wants a row number it did not have to think of. Corvid has no way to ask for one, so programs invent it:

```corvid
row = Ticket(Ticket.all().count() + 1, input.customer, input.message, triage(input.message))
return match Ticket.insert(row):
    Ok(saved) -> "Ticket " + saved.id.to_string() + " is " + saved.priority
    Err(_) -> "Could not save the ticket"
```

That is the README. `count() + 1` gives a number already in use as soon as one row has been deleted, and two requests at once get the same number, so one is refused. The tester wrote `max(id) + 1`, which has the second fault. Both read the table before every insert. The `Err` arm exists only because the number might be taken.

## The design

The key says the table numbers it, and a new row is added without one.

```corvid
table Card in board:
    key id: Int numbered
    title: String
    column: String

agent add_card(title: String) -> String:
    card = Card.add(title, "To do")
    return "Card " + card.id.to_string() + " added"
```

- **`key id: Int numbered`.** One word after the type. The table gives each new row the next number.
- **`Card.add(...)`** takes the row's other fields, in the order declared, and returns the stored row with its number and revision 1.
- **A number is never given twice,** not after a delete and not to two requests at once. The database assigns it in the same statement that stores the row. Numbers may skip: a row refused for a `unique` value uses one up, as a sequence does in any database.

### What `add` returns

- A table with no `unique` rule: the row. Nothing can refuse it, so there is no `Result` to unwrap and no arm for a case that cannot happen.
- A table with a `unique` rule: `Result<Card, Conflict<Card>>`, whose conflict is only `Taken(holder)`, as `insert` has today.

Adding a `unique` line to a table therefore changes what `add` returns, and the compiler points at every call that must now say what happens when the value is taken. That is the rule the rest of Corvid follows: the program is told where a new failure can reach.

### Rules, each a compile error that says what to write

- `numbered` is for a key of type `Int`. On a `String` key or a field that is not the key, the error says so.
- A table has one key when it is numbered. With a key of several fields, the error says a numbered key stands alone.
- `Card.insert(row)` on a numbered table is refused: "`Card` numbers its own rows; write `Card.add(...)`". One way to make a row, so a hand-picked number can never run into the table's own. (Bringing rows in with their old numbers is a narrowing; see below.)
- `Card.add(...)` on a table that is not numbered is refused: "write `Card.insert(row)`, or declare the key `numbered`".
- `Card(...)`, the row written out in full, still takes every field including `id`. It is how a row already read is rebuilt (`Card { column: "Done", ..card }` is unchanged). Only `add` leaves the number out.

### In the database

- SQLite: `"id" INTEGER PRIMARY KEY AUTOINCREMENT`. `AUTOINCREMENT` is what keeps a deleted row's number from being used again.
- PostgreSQL: `"id" BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY`. *Slice 2; until then a numbered key on a PostgreSQL database is a compile error.*
- `corvid migrate plan` writes this for a new table.

### Replay, effects, budgets

- `add` is recorded as `table:Card.add` with its arguments and the stored row, number included. A replay returns the recorded row and opens no database, so a replayed run sees the same number.
- `add` uses `db_egress_write`, as `insert` does. A calc and a `@deterministic` agent cannot call it.
- Nothing is charged to a budget beyond what `insert` is.

## Every tier

- **Backend:** one statement instead of a read and a write, and no race.
- **Interface:** a form built from the input type never shows a number field, because the program never has one to fill. The stored row's `id` comes back for the page's link.
- **AI:** an assistant calling the action that adds a row is never asked for an id and cannot invent one.

## Alternatives considered

- **`Card.insert(Card(0, ...))`, with `0` meaning "you choose".** A magic value: `0` is a real number somewhere, and the type cannot tell a chosen key from an unchosen one.
- **Leave `id` out of the row's constructor.** Then `Card(...)` builds a value with no `id`, and reading `row.id` before it is stored has no answer.
- **`key id: Int = next`** or `auto`. `numbered` says what the reader sees happen; `auto` says how. `= next` looks like a default value, which a later feature should be free to mean.
- **`Card.new(...)`.** Reads as a constructor, which `Card(...)` already is. `add` says the row goes into the table.
- **`add` always returning a `Result`.** Consistent with `insert`, and it makes every program with a plain table write an arm for a refusal that cannot happen. The README's `Err(_) -> "Could not save the ticket"` is that arm.
- **A UUID key instead.** Useful, and a different thing: people ask for "card 12". It can follow as `key id: String` with a generated value.

## Narrowings, each temporary and refused by name

1. **A table that already exists cannot become numbered yet.** SQLite cannot add `AUTOINCREMENT` without rebuilding the table. *As built:* the first `add` of a run reads how the table was created and refuses, by name, a table made without it; `corvid migrate plan` does not yet see the difference. Widening: the planner writes the rebuild and refuses until it has.
1. **A table with `Secret` columns cannot be numbered yet** (found while building): a sealed column is sealed to its row's key, which a numbered row does not have until it is stored. A compile error. Widening: seal after the number is known, in the same transaction.
2. **Rows cannot be brought in with their old numbers,** since `insert` is refused on a numbered table. Widening: an import that sets the numbers and moves the table's counter past them.
3. **Interpreter only,** as all tables are today.

## Slices

1. `numbered` in the grammar, the declaration and the checker's rules; `add` typed and run on SQLite; the planner's column for a new table; the refusal for an existing one; replay; the reference and the book.
2. PostgreSQL.
3. The README's example and the tester brief's dry-run program use it.
4. A table that already exists becomes numbered.

## Not in this proposal

Generated `String` keys. A counter a program can read or reset. Numbers scoped to a tenant.
