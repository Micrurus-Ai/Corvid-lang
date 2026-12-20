# Tables in native code

Status: proposed 2026-12-16 and reviewed the same day by the session that builds the native side; its six points are in the text. Issue #735.

## What is wrong today

A program that declares a table runs with `corvid run` and `corvid serve`. `corvid build` refuses it:

```text
program reads or writes table `Card` - table operations run on the interpreter for now; native tables are planned
```

So no program that stores data can be built into a binary. That includes the task board `corvid new board` writes, and everything that sits on tables: the start-up check for a missing or unmigrated table, live rows, a reversible action's record of what it changed. Under the rule that a feature is done when it runs on the interpreter and in native code, every table feature has its native half open until this exists.

## The program this must run

Nothing in the source changes. The same file runs both ways (this one passes `corvid check` on 0.2.4):

```corvid
database shelf:
    engine: sqlite
    location: "shelf.db"

table Book:
    key isbn: String
    title: String
    copies: Int where between(0, 1000)

agent lend(isbn: String) -> String:
    return match Book.get(isbn):
        None -> "no such book"
        Some(book) -> lent(Book.save(Book { copies: book.copies - 1, ..book }))

agent lent(outcome: Result<Book, Conflict<Book>>) -> String:
    return match outcome:
        Ok(saved) -> "lent; " + saved.copies.to_string() + " left"
        Err(Changed(current)) -> "someone else changed it; " + current.copies.to_string() + " left"
        Err(Deleted) -> "it was removed"
        Err(Taken(holder)) -> "held by " + holder.title

agent low_stock() -> List<Book>:
    return Book.where(b -> b.copies < 2).order_by(b -> b.title).take(10)
```

Done is: one test builds this program and runs it on the interpreter, and compares every answer, every conflict and every recorded step.

## The design in one paragraph

The interpreter does two things for a table operation. It describes the table to the runtime (`TableRef`), and it turns a record value into a row of column values and back. The runtime does the rest: the SQL, the revision check, the conflict, the recording for replay, the commit announced to live subscriptions. Native code will call the same runtime operations. What has to move is the describing and the converting, out of the interpreter and into `corvid-runtime`, written over plain data, so that both callers use one copy. Native code then has very little of its own: it hands the runtime a value and a table's number, and gets a value back.

## The six questions

### 1. How a row crosses

**As the record's public JSON, through the type descriptor native code already has.** A native record becomes JSON with `typed_json::native_value_to_json(value, plan, typeinfos)`, the path actions, routes and jobs use today. The runtime turns that JSON object into a `Row` of column values by the table's column kinds, runs the operation, turns the stored row back into JSON, and `native_value_from_json` builds the record.

The alternative is field by field through typed calls: one call per column per row, with a call for each column kind. It is faster and it is a second description of every column kind in the code generator, which is the copy this proposal exists to avoid. It stays a named widening: when a measured program shows row conversion is what it waits on, a typed path for the scalar kinds is added behind the same runtime function.

**One conversion, in the runtime.** Today `to_column` and `from_column` in `crates/corvid-vm/src/interp/tables.rs` convert an interpreter `Value` straight to a column value. A JSON path beside them would be a second copy of every rule in them (a `Decimal` stored as exact text, an `Instant` as sortable text, a `Bool` SQLite gives back as an integer). So:

- `corvid_runtime::tables` gains `column_from_json(kind, nullable, json)` and `json_from_column(kind, nullable, column)`, and `row_from_json` / `json_from_row` over a table's columns.
- The interpreter's `value_row` and `row_value` become: encode the record as public JSON (which it already does for every `Json` column), then call these. The direct `Value` conversion is removed.
- Measured before it merges: 10,000 rows read and 10,000 written on SQLite, before and after, three runs each, the numbers in the dev-log. If the interpreter is more than a tenth slower, the direct path stays for the scalar kinds, with a test that sends every column kind through both and compares, and a comment that says why there are two.

**What does not cross as JSON, and is refused by name at first:**

| In the table | Why | First behavior in a built program | Widening |
| --- | --- | --- | --- |
| A `Secret` column (encryption at rest) | A secret has no public JSON; that is the point of it | `corvid build` refuses the table, naming the column | A sealed column crosses as its ciphertext; the runtime seals and opens it. Its own slice. |
| An `Embedding` column and `nearest` | A vector as JSON numbers is large and loses nothing, but the model check and pgvector path need their own tests | `corvid build` refuses, naming the column or the `nearest` | Its own slice, after `where`. |
| A `grounded` table's `get` | The row comes back grounded by its own source | `corvid build` refuses the `get`, naming the table | Its own slice, on the native grounded values already built. |

Each is a refusal at build time, never a table that half works.

### 2. Who owns what

The rule native code already uses for runtime calls, unchanged: **arguments are lent, a counted result is given back holding one reference.** A table call does not release its row argument and does not keep it; the JSON it makes from it is the runtime's own. The record, `Option` or `Result` it returns is new and the caller owns its one reference.

The runtime's table operations are `async`. The calls run the way prompt and tool calls run from native code today, through the bridge's own runner; no new `block_on` is added to `ffi_bridge` (a test in the repository forbids it).

### 3. Failure

A table operation never traps. Each outcome is one of two things, and it is the same thing the interpreter gives:

| What happened | In the program |
| --- | --- |
| `get` finds no row | the value `None` |
| `insert` or `add`: the key, or a `unique` value, is held | the value `Err(Taken(holder))` |
| `save` or `delete`: the stored row has another revision | the value `Err(Changed(current))` |
| `save` or `delete`: the row is gone | the value `Err(Deleted)` |
| `add` on a table with no `unique` rule is refused by the engine | a carried failure, with the interpreter's sentence |
| The database cannot be reached | a carried failure naming the database |
| The table is missing or lacks a column | a carried failure with the migrate commands (and a built server refuses to start first, #730) |
| A stored value is not what the declaration says | a carried failure naming the column and what was found |
| A refined field's rule does not hold (`copies` outside `between(0, 1000)`) | a carried failure with the refinement's own sentence, as for any native record |
| `take` with a negative count | a carried failure, the runtime's `refuse_negative_take` sentence |
| An `atomic:` block inside another | refused by the checker, so a built program never meets it; `corvid_atomic_begin` still refuses a second open transaction with the interpreter's sentence, as a carried failure |

"A carried failure" here is the mechanism native code already has for a failed prompt or tool call: the call returns, the failure travels to the caller, a server answers 500 with the public failure text and a program ends with the message. A table entry point raises it with `ffi_bridge::outage::fail_error(message, &RuntimeError, call)`, with the step's name as `call` (`table:Book.get`, the name the step is recorded under), and returns a placeholder value. It does not use `held_or_trap`, which traps outside a library call. (Answered in review, 2026-12-16.)

**The conflict values need a native form first.** `Conflict<T>` has no native layout today, and a native `match` does not run `Err(Changed(current))`. That is its own slice, before writes, on the native side.

**A stored value that breaks a refinement fails where the record is built.** A row written before a rule was tightened can hold `copies = 5000` under `between(0, 1000)`. In a built program the record is built by `native_value_from_json`, so that is where it must fail, as a carried failure with the refinement's sentence, and the interpreter must give the same. Test: `a_stored_value_that_breaks_its_rule_fails_the_read_both_ways`, which writes the row with plain SQL and reads it with `get` and with `where` on both. What the interpreter does with such a row today is checked in slice 1, before the test is written against it. Checked 2026-12-18: the interpreter stops the run with "a stored `Book` row breaks `Book.copies` must be between(0, 1000): it holds 5000", and a `try` does not catch it, since it is not an outage. A built program gives the same words and the same stop, for `get`, for a query and under `try`.

### 4. `where` with a lambda

**The lambda never runs.** `Book.where(b -> b.copies < 2)` is read at lowering by `corvid_types::table_ops::query_condition`, the same function the checker uses, into a condition over columns with holes for the values. `IrExprKind::TableQuery` carries that condition; what is evaluated at run time is only the values, in the order `corvid_ir::table_query_operands` gives them. The same holds for `order_by(b -> b.title)`: it names a column.

So native code needs no function value for a query. It evaluates the operands, and passes them with the query's number. This does not wait on lambdas over records in native code.

**One builder for the SQL filter.** The interpreter's `table_filter` turns the IR condition and the evaluated values into a `TableFilter`. It moves into the runtime over a plain description of the query (below), so the built program and the interpreter build the filter with one function.

### 5. `atomic:` blocks

The runtime offers `table_begin(database, location, engine) -> TableTransaction`, `table_commit(transaction)` and `table_rollback(transaction)`. Every table operation takes the transaction it runs inside through `TableRef::transaction`.

Native code emits, for a block that touches a table:

1. `corvid_atomic_begin(database_number)`. It refuses if a transaction is already open in this run.
2. The body. Each table call inside finds the open transaction itself; the code generator passes nothing.
3. On each way out of the block:
   - the body reached its end: `corvid_atomic_commit()`;
   - a carried failure inside: `corvid_atomic_rollback()`, and the body's failure is the one reported. A rollback that itself fails does not replace it, because nothing was committed.

There is no third way out. The checker already refuses, inside an `atomic:` block and inside any agent the block calls: a `return`, a `break` or `continue` that leaves the block, another `atomic:` block, `approve`, `yield`, `parallel:`, `parallel for`, `try ... else`, and any tool, prompt, Python or imported call. Native code builds only checked programs, so it meets none of them and refuses nothing of its own here. In particular nothing runs side by side inside a block, so one transaction is never used from two arms.

**Where the open transaction lives.** In the bridge's per-run slots, the ones `swap_arm_slots` moves, so it follows the run and not the thread: two requests in a built server each have their own, and an agent called inside the block writes inside it, as the interpreter's callee inherits `table_transaction`. A block that touches no table emits none of this.

**A second line behind the emitted rollbacks.** When a handler or `main` returns to the runtime with a transaction still open in its slots, the runtime rolls it back and reports it loudly, naming the database: that is a code generator bug, never a state a program can reach, and it must not leave a connection holding a transaction. Held by a test that opens one through the entry points and returns without closing it.

A `Result` that is `Err` inside the block is a value, not a failure: the block still commits unless the program leaves it. That is the interpreter's behavior and stays.

**As built (2026-12-17, issue #735's native half).** The three entry points take what this section names, with two changes, each recorded here:

- `corvid_atomic_begin(database)` takes the database's name, which the IR's `IrStmt::Atomic` already carries, and the runtime finds its declaration among the registered tables. A number would need a second numbering of databases, kept in step with the first.
- The open transaction is held per thread, not in the arm slots. A run's native code stays on one thread from start to end. The one thing that moves it to other threads, a `parallel:` block or a fan-out, cannot sit inside an `atomic:` block, and an arm that runs a block of its own begins and ends it on its own thread. So per-thread holding gives every case above the same answer as per-run holding, with no new slot to swap.

The rollback paths are: a `?` that returns from inside the block, through the one function every native return goes through (`emit_function_return`), which rolls back first while a block is being lowered; a failure that stops the run, which never commits; and a stop a library holds, which `corvid_atomic_commit` rolls back instead of committing. The second line is in `corvid_runtime_shutdown`. Held by `crates/corvid-driver/tests/native_atomic_blocks.rs`, which runs the starter board's `add_planned`, a `?` that rolls a block back, and a failure inside a block on both tiers and compares the answers, the rows kept and every table call in the two traces. Also by `table_exports.rs::a_block_left_open_when_the_run_ends_keeps_nothing`.

### 6. The test that runs both

One helper, `the_same_both_ways(source, calls)`, new in `crates/corvid-driver/tests/`: it runs each call on the interpreter and in a built binary, each against its own empty SQLite file created by the same migration, and compares the answers and the recorded table steps. It also runs the binary with the leak detector and requires allocations to equal releases, as the code generator's own `assert_parity` does. (That helper is private to `corvid-codegen-cl/tests/parity.rs`, takes no database and compares one number, so it is not reused; answered in review, 2026-12-16.)

Existing tests that take it, one or more per slice:

- `crates/corvid-driver/tests/tables_e2e.rs::table_operations_run_with_revision_checked_writes` (get, insert, save, delete, each conflict);
- the query tests in the same file (`where`, `order_by`, `take`, aggregates);
- the atomic tests in the same file (commit, early leave, failure inside);
- `crates/corvid-cli/tests/serve_missing_tables.rs`, three tests, against a built server (#730).

Postgres runs the same tests in CI where the interpreter's do.

## What moves into the runtime

All of it is in `crates/corvid-vm/src/interp/tables.rs` today, tied to the interpreter's types. Each move is its own refactor commit with no change in behavior, and the interpreter calls the moved code.

| What | Today | Becomes |
| --- | --- | --- |
| A declared table as plain data: name, database (engine, location, TLS, connections, key secrets), keys, columns, kinds, `unique`, `grounded` | built from `IrTable` and `IrType` each time, in `table_target` and `column_kinds` | `corvid_runtime::tables::DeclaredTable`, owned, with `fn target(&self, transaction) -> TableRef`. The interpreter builds one per table from the IR; the compiler writes the same data into a built program. |
| Record to row and back | `value_row`, `row_value`, `to_column`, `from_column` | `row_from_json`, `json_from_row` (question 1) |
| The key live subscriptions identify a row by | `live_key` | computed in the runtime from the row's JSON and the table's keys, so no caller passes `row_key` |
| A query's filter | `table_filter`, `query_value` | built in the runtime from a `DeclaredQuery` (condition, order, take, aggregate, with numbered holes) and the evaluated values |
| What a reversible action records about a write | `record_change` | called inside the runtime's write, which already has the row before and after |
| The start-up check | done: `TablePresence` (#736) | a built server calls it with its `DeclaredTable`s |

## What native code adds

- **In the binary:** a table of `DeclaredTable`s and one of `DeclaredQuery`s. Each is one serde type in `corvid-runtime`, written as JSON by the compiler and read once at start; the interpreter builds the same type from the IR, so there is no second description to drift. A `DeclaredTable` carries the *name* of a database's key secret and of its location's environment variable, never a value: a binary holds no secret, and the value is read from the environment when the program runs, as today.
- **Runtime entry points**, each taking the table's or query's number, the lent value with its type plan, and returning a counted value: `corvid_table_get`, `corvid_table_insert`, `corvid_table_add`, `corvid_table_save`, `corvid_table_delete`, `corvid_table_query`, `corvid_table_aggregate`, `corvid_atomic_begin`, `corvid_atomic_commit`, `corvid_atomic_rollback`.
- **In the code generator:** lowering of `IrExprKind::TableOp`, `IrExprKind::TableQuery` and the atomic statement to those calls, and `native_ability.rs` no longer refusing them, except the three narrowings above, each with its own sentence.

### The entry points, as agreed (2026-12-16 and 17)

Settled with the session that owns native code, modelled on `corvid_runtime_call`, which the code generator already lowers, so no new conversion is written.

- **`corvid_register_tables(tables)`**, once at start: a JSON array of `DeclaredTable`, written by the compiler from `DeclaredTable::from_ir`. A table's number is its place in that array; the code generator decides the order.
- **`corvid_table_get(table, args, arg_count, plan, plan_len, typeinfos, payload) -> i64`**, and the same shape for `insert`, `add`, `save` and `delete` as they are built:
  - `get`: one public-JSON text per key field, in declaration order.
  - `add`: one text per argument, in the call's order; the runtime takes the field names from `DeclaredTable` (the row's fields in declaration order without the numbered key). The order is fixed when the program is compiled, and the `DeclaredTable` in the same binary is the same declaration, so a column cannot shift.
  - `insert`, `save`, `delete`: one text, the row's public JSON object, by field name.
  - The answer is the operation's result type as the checker gave it (`Option<Book>`, `Result<Book, Conflict<Book>>`), built as public JSON and decoded into the plan as a tool's answer is. The value written to `payload` holds one reference, the caller's.
  - First, if a failure is already held in the statement, nothing runs and `payload` is zero. A database failure is carried as a failed tool call is, named `table:<Table>.<op>`.
- **An internal compiler error, never a failure a program can catch:** a table number no table has, or an operation before registration.
- **Refused by name, by the compiler** (`corvid_ir::table_not_native`, the rule): a grounded table, and a column holding a `Secret`, an `Embedding` or a `Grounded` value anywhere inside it. `corvid_register_tables` refuses what it can see of the same as an internal compiler error: a grounded table, a sealed column and an embedding. A built program carries no types, so a `Grounded` value inside a column is the compiler's alone to see. `Uncertain` in a column is refused by the checker for every program.

- **Field rules on `add`.** `add` takes its values one by one and no record is built, on either tier. Each tier's caller holds each value against its field's rule before the call, with the check it uses for every other refined value: the interpreter's `hold_field`, and the code generator's `hold_refinement`, both reading the one `corvid_ast::Refinement` and saying the same sentence. The runtime's `add` takes the values as given.
- **Around a write**, both tiers go through the same runtime code: the commit names the row by `DeclaredTable::live_key`, and a reversible run records the change with `DeclaredTable::record_write`. Both were moved out of the interpreter for this, with no change in behavior. The proposal had them called inside the runtime's own write functions; they are called by each tier's caller of those functions instead, which keeps one copy without changing the write functions' signatures.

**Built:** registration and `get` (2026-12-17), then `insert`, `add`, `save` and `delete` (the same day), then `atomic:` (the same day, section 5), then a query's rows (2026-12-18). Aggregates follow in the same shape.

- **A query's rows,** as built: `corvid_table_query(table, query, args, arg_count, plan, plan_len, typeinfos, payload)`. `query` is the `DeclaredQuery` text the compiler wrote beside the call: the condition with its compared values as holes, the order, `descending`, and whether `take` follows. It is not registered at start, because the call site holds it whole and it is small beside a database round trip; a table of queries read once at start is the widening if a measurement asks for it. The values come as public-JSON texts in the order `corvid_ir::table_query_operands` gives them, and `DeclaredFilter::filter` fills the holes on both tiers: the interpreter through `QueryOperands` over its values, a built program through the same trait over JSON, with `compared_value` keeping a `Float` against an `Int` column a float on both. An inner `keys()` query carries its table's `DeclaredTable`. A bare `None` is encoded as `null` by the code generator, since it has no element type to encode by.

### Aggregates in native code (designed 2026-12-18)

An aggregate stage (`count`, `sum`, `min`, `max`, `count_by`, `sum_by`, `keys`, `by_key`) is answered by the runtime on both tiers, from one implementation:

- **Plain data.** `DeclaredQuery` gains `aggregate: Option<DeclaredAggregate>`: the stage, its column and its grouping key, by name. How a total is added follows from the column's `ColumnKind` in the `DeclaredTable`: `Integer` is added by the database, which refuses a total past 64 bits on both engines; `Decimal` and `Duration` are read as values and added exactly in the runtime with `corvid_decimal` and `corvid_time`, the crates the interpreter's `+` calls.
- **The answer is public JSON** of the stage's type, built in the runtime: a number, a total's canonical text, `null` or the value for `min` and `max`, a list for `keys`, and for a map the public form of `Map<K, V>`. The interpreter decodes it into its value with the type the checker gave the stage; a built program decodes it with the plan, as for every table call. The interpreter's own adding, row reading and grouping in `eval_table_aggregate` move into the runtime and are deleted, in a refactor commit with no change in behavior.
- **An overflowing total stops the run,** as `+` does, with the decimal or time crate's own words: the interpreter's arithmetic error, and in a built program `held_or_trap`, which a native `Decimal` add already uses. It is not an outage, so no `try` catches it, on either tier.
- **A map keyed by `String` keeps the database's order.** Its public form is a JSON object, and the workspace's `serde_json` does not keep key order, so an object would put the keys in byte order. The database orders them by its collation, which on Postgres need not be byte order. The interpreter's map is in the database's order today, so routing it through an object could change an answer under `corvid serve`. So the runtime answers a grouped stage as its entries in order (an array of `[key, value]` pairs, whatever the key's type), and each tier builds its map from them in that order: the interpreter directly, and a built program through a `Map` plan that reads the pairs form. Until that plan reads pairs for a `String` key, a built program refuses a grouped stage over a `String` key by name; every other key, and every ungrouped stage, is built in this slice.
- **`nearest`** stays refused. It needs `Embedding` columns, the widening in slice 8.

The test: `tables_aggregates.rs`'s programs run on the interpreter and as a built binary, each on its own database, with the answers and allocation counts equal, and an overflowing `Decimal` total stopping both with the same sentence.

**Built 2026-12-18, the ungrouped stages.** `count`, `sum`, `min`, `max` and `keys` run in a built program, through `corvid_table_query` with the stage in the `DeclaredQuery`. `by_key` too answers its rows as stored (`AggregateAnswer::Rows`), so each tier reads a row as it reads any row, a sealed column included. Building showed a second limit on grouped stages: native maps hold only text-held keys, so a `Bool` or `Int` key is refused by the native map check before the order question arises. All three grouped stages wait on native maps with those keys and on the ordered decode above; the widening is on the backend roadmap.

**Built 2026-12-18, grouped stages over a text-held key.** A table query's answer is decoded with `corvid_public_json::decode_entries_in_order`: its outermost map is read from the ordered pairs whatever its key, and a map inside it, like everything a person or a program sends, keeps its public form. So `count_by`, `sum_by` and `by_key` over a `String`, `Decimal`, time, currency, locale or `Bytes` key run in a built program in the database's order. `Int` and `Bool` keys wait on native maps that hold them.

## Three tiers

- **What the backend knows that the others can use.** A built server holds its tables as data, so the start-up check, the live rows a page subscribes to and an action's conflict behavior are the same in a binary as under `corvid serve`, from one declaration.
- **What the interface gets for free.** Nothing new to write: a form whose save returns `Changed(current)` shows the same conflict from a built server, because the conflict is the runtime's value on both.
- **What an assistant can do.** An action an assistant may call that writes a row is recorded as the same `table:<Table>.<op>` step in a built program, so its run can be replayed and, where the action is reversible, undone. Nothing new is exposed.

**The gain, to measure:** the task board built into one binary. Today that is refused; done is `corvid build` on the unchanged file and the board's own tests passing against the binary. (It also needs forms in a built server, which is separate work.)

## Alternatives considered

1. **A built program embeds the interpreter for table operations.** No new conversion, and every feature arrives at once. It makes the binary carry the interpreter, which the rules rule out ("a built program does not carry the interpreter"), and hides which half ran.
2. **The code generator writes SQL calls itself**, against a small native database layer. Fastest. It is a second implementation of revision checks, conflicts, recording and live commits, each of which has had its own bugs once already.
3. **Rows cross field by field through typed calls.** Covered under question 1: kept as a widening behind the same runtime function, added on measurement.

The chosen design is the only one with a single implementation of what a table operation means.

## Slices

Each lands with the test that runs both. Order agreed with the reviewer's expectation, with the moves first because every later slice calls them.

1. **The moves** (no behavior change): `DeclaredTable`; row and JSON; the live key; the measurement. Interpreter only, by construction.
2. **Read one row:** `get` in native code, and the helper that runs both ways.
3. **Conflict values in native code:** a native form for `Conflict<T>`, and `match` on `Err(Taken(holder))`, `Err(Changed(current))` and `Err(Deleted)`. The native session's; writes wait on it.
4. **Write:** `insert`, `add`, `save`, `delete`, with each conflict and each refined field held.
5. **Queries:** `where`, `order_by`, `take`, then aggregates.
6. **`atomic:`**, with the runtime's second line for a transaction left open.
7. **A built server runs table operations, and checks its tables before it listens** (#730). Designed 2026-12-17:
   - **The operations.** The route runner registers the tables its operations reach at start, as a built program does, and the code generator lowers a table operation in a route's handler as it does in a built program's agent. Each request is its own runner process, so each opens its database for that request.
   - **The check.** The server cannot ask a database itself: it is a standalone crate that does not link the runtime. So it asks its runner, as it already does for sign-in (`CORVID_SIGN_IN_CHECK`). Before it listens, it runs the runner once with `CORVID_TABLES_CHECK=1` and `CORVID_SERVER_NAME` set to its own binary's name. The runner asks the runtime's `TablePresence` about each table and prints any warning on stderr. If a table is missing or behind, it prints the refusal and exits 1, and the server prints that refusal and exits 1 without listening.
   - **Which tables.** The same set `corvid serve` checks: every table the program declares (`corvid_driver::program_tables`), not only those an operation reaches. The driver writes them as `DeclaredTable`s into the runner's table (`checked_tables`), so the runner reads plain data and no second walk over the program exists.
   - **The sentence.** It is the runtime's (`TablePresence::refusal`), with the server's binary name in place of `corvid serve`.
   - **Proof.** The three tests in `serve_missing_tables.rs`, run against a built server too, and a both-servers case in `native_routes.rs` where a route reads and writes a row on each server and the answers match.
7a. **A job runner runs table operations** (2026-12-18). The job runner already registers the program's tables at start, through the same start-up code as a built program, so only the refusal is lifted. Each job's outcome is the interpreter executor's, held by one test that runs the same jobs both ways (`native_job_runner_tables.rs`). A job runner does not check its tables at start, because the interpreter's worker does not either. That check for both is filed on the backend roadmap, not decided here: refusing to start would change what the interpreter's worker does today.
7b. **A library runs table operations** (2026-12-18). A library has no `main`. Its declarations are installed by `corvid_library_declare`, which its runtime calls before it starts, so the tables are registered there, beside its models and `traces:`. A failing operation is a carried failure, as the proposal's question 3 says, and returns to the host as the call's `RuntimeError` status with the interpreter's words. The host keeps running, and a later call succeeds once the table exists. One test makes the same calls on the interpreter and through `corvid_call_agent` (`library_tables.rs`). With this slice, every native target runs table operations.
8. **The three widenings**, each its own slice: sealed `Secret` columns; `Embedding` columns and `nearest`; a `grounded` table's `get`. Sealed columns proposed and built 2026-12-20: [sealed columns in native code](sealed-columns-in-native-code.md).

Slices 1 and the runtime entry points are the session's that wrote this; the code generator and `native_ability.rs` are the native session's. Neither starts on the other's files without a message.

## Out of scope

- Forms and pages in a built server (separate work, already under way).
- `corvid migrate` in a built program: migrations stay a command run before the program starts. A built program refuses to start on a table that is missing or behind (slice 6); it never creates or changes one.
- A typed, field-by-field row path (the widening under question 1).
- Any change to source syntax, to what the checker accepts, or to stored data. Under [what may change](../stability.md), nothing here changes what a correct program does; a program `corvid build` refused starts to build.
