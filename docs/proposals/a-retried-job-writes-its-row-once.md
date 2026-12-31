# A retried job writes its row once

**Status:** Proposed and built 2026-12-28, on the interpreter and in native code. The owner agreed on 2026-12-23 that durable jobs should save their table writes, "in a separate proposal" ([an approval step runs once](an-approval-step-runs-once-and-names-who-may-approve.md), answer 5). This is that proposal for table operations.

## The problem

A durable job that fails is run again from its first line. Its journal answers every model call and tool call an earlier attempt finished, so none is made twice. A table operation never read the journal: inside a durable job every read and write ran live (`recorded_table_op` looked for a record only outside a job). So a job that added a row, failed at a later step and ran again added the row a second time.

Reproduced on the interpreter, on SQLite, with a job that writes, fails at a tool call and runs again. What the retried job left, against what one run leaves:

| The job does | One run | The retried job, before |
|---|---|---|
| `Entry.add("milk")` | 1 row, answers entry 1 | 2 rows, answers entry 2 |
| `Note.add("milk")`, `unique text` | `Ok`, note 1 | `Err(Taken)`, "taken by note 1": the job's own earlier row |
| `Shelf.insert(...)` | `Ok`, revision 1 | `Err(Taken)` by its own earlier row |
| `Shelf.get(1)` then `Shelf.save(...)` | title `Reading!`, revision 2 | title `Reading!!`, revision 3: saved twice |
| `Shelf.delete(...)` | `Ok` | `Err(Deleted)`: "already gone" |
| two `add`s in an `atomic:` block | 2 rows | 4 rows |

The book says of a retried job that "no paid model call and no tool with a side effect is repeated". A table write is the side effect most jobs have.

## What a developer writes

Nothing new. The same program, in a job, now does this:

```corvid
table Invoice in books:
    key id: Int numbered
    customer: String
    total: Decimal

@retry(max_attempts: 3, backoff: exponential 250)
agent bill(customer: String, total: Decimal) -> String:
    invoice = Invoice.add(customer, total)
    receipt = send_receipt(customer, invoice.id)
    return "invoice " + invoice.id.to_string()
```

If `send_receipt` fails, the job runs again. `Invoice.add` is not made again: it answers the invoice the first attempt stored, with the same number, and `send_receipt` is called with that number.

## The rule

**In a durable job, a table operation an earlier attempt finished is answered as it was then. One it had not reached is made.** This is the rule the journal already has for a tool call, and the rule a replay has for every table operation, so there is one rule for all three.

- **A write** an earlier attempt finished is not made again. It answers the outcome recorded then: the stored row with its number and its revision, or the conflict (`Taken`, `Changed`, `Deleted`) it was given.
- **A read** an earlier attempt finished answers the rows it returned then.
- An operation is matched as a journaled call is: by what it is (the table, the operation, its arguments) and how many identical operations came before it in the attempt.
- An `atomic:` block that committed is answered whole. A block that was undone left no record, and all of it is made again.

### Why a read is answered from the record

There were two choices for a read between writes: answer it as the first attempt saw it, or read the table as it is today.

Reading fresh breaks the job in the ordinary case. A job that reads a row, changes it and saves it would, on its second attempt, read the row its own first attempt saved. Its `save` would then carry other values than the recorded one, match no record, and be made again (the table above: `Reading!!`, revision 3). A job that checks "is this customer billed yet?" before billing would see its own earlier bill and take the other branch.

A tool call that reads the world (a price lookup, an HTTP `GET`) is already answered from the journal on a retry, for the same reason. A retried job is the same job continuing, not a new job: it sees what it saw up to the point it stopped, and the world as it is from there on.

A request held for approval makes one exception: a read of a table the request never wrote runs fresh, because that read is the check a reviewer's approval rests on, and it may be days old. A job's retry follows its failure by seconds or minutes and has no reviewer, so it has no such exception. A job that must see today's data after a long wait reads it in a step the earlier attempt had not reached, which is every step after the one that failed.

### What can happen between a write and its record

The job's journal is in the queue's database. A table is in the program's database. They are two stores: the queue is a SQLite file of its own (`CORVID_JOB_QUEUE`), and a table may be in another SQLite file or in PostgreSQL. No transaction spans them. If a write's record were a journal row, a job stopped after the write committed and before the journal row was written would write again on its next attempt. Since a job's runner is killed with its worker, that moment is reachable.

Three designs were considered.

1. **Say so in the documentation**: "at least once between a write and its record". Honest, and weak: the developer is left to make every write safe to repeat, which is what the journal exists to spare them.
2. **Find the row by the job's own key on a retry**: store an idempotency key with each row. It needs a column on every table a job writes, which the developer must declare or a migration must add, and it does not cover a `delete` or a conflict.
3. **Keep the write's record in the table's own database, in the write's transaction.** Chosen. The record is a row of a small table, `corvid_job_writes`, in the same database as the table written. The row and its record commit together or not at all, on SQLite and on PostgreSQL, whatever the queue is kept in.

So:

- **A write outside an `atomic:` block** runs in a transaction of its own: the write, then its record, then the commit.
- **A write inside a block** is recorded in the block's transaction, and with it every read the block made before it. A block that committed has all its records; a block that was undone has none.
- **A read outside a block**, and the reads of a block that wrote nothing, are recorded in the job's journal. A read changes nothing, so it has nothing to commit with; if the job stops between a read and its record, the read is made again and nothing has been done twice.

The record table is made, in the write's transaction, the first time a job writes to a database that has none:

```sql
CREATE TABLE IF NOT EXISTS "corvid_job_writes" (
    "job" TEXT NOT NULL,
    "label" TEXT NOT NULL,
    "outcome" TEXT NOT NULL,
    PRIMARY KEY ("job", "label")
);
```

If the record cannot be written (the database's role may not create a table, say), the write is not kept and the job fails with a message naming the table. A job is never left writing without a record.

### What is still open

- **A write inside a function a prompt called** is recorded by the prompt, with the function's result, in the journal. A job stopped between that write and the function's result repeats it. The stronger form routes it through the same record.
- **The record's rows are not removed** when a job ends. Each is one row per write, holding the row written. Removing a finished job's rows needs the queue to tell each database, and is filed.
- **`corvid migrate plan` does not write the record table.** It is made on first use. A database whose role cannot create a table needs the statement above run once by someone who can. The stronger form writes it in the first planned migration, as `corvid_embedding_models` is.
- **A value that differs between attempts** names a different operation. A tool's answer is journaled, so it does not differ; a random token and a secret are never journaled, so a row holding a fresh random token is written again. That is the journal's rule for tools too. Whether every way of reading the clock is journaled was not checked here.
- **A request held for approval** records its table writes beside the held request in the data directory, after the write commits. It has the same two-store gap this proposal closes for jobs. Filed.

## The three tiers

- **Backend:** the write and its record are one transaction. The developer writes no idempotency key and no "did I already do this" query.
- **Interface:** a durable action run in `corvid serve` is a job, so a person who starts a long action and watches its progress sees each row appear once, however many times the run was retried. Nothing new to write.
- **AI:** an agent's tool call that fails after the agent has written rows no longer doubles them on the retry, and the model is not called again either. The whole attempt is answered up to the step that failed.

Less code than a separate stack: a Python worker with a queue library needs an idempotency key per write and a lookup before each one. Here the same program is correct with no added line.

## Both engines

A built program calls the same `Runtime::table_add`, `table_insert`, `table_save`, `table_delete`, `table_get`, `table_query` and `table_aggregate` the interpreter calls (`ffi_bridge/table_exports.rs`), and the change is inside them. No native call site changes. One test runs a job as a built program, and each engine finishes a job the other began.

## Stability

[What may change](../stability.md): "data and traces written by an earlier release are read by every later one".

- A journal written by an earlier release holds no table operation. The job resumes on it: what it holds is answered from it, and each table operation is made once and recorded from then on. A test builds such a journal by hand.
- What a correct program does changes: a retried job no longer writes twice. It has its own heading in the release record.
- A trace is unchanged: an operation answered from the record appears as the call and its outcome, as before, and the transaction a job's lone write runs in is not in the trace.
- The name `corvid_job_writes`, its columns and the label form `call/table:<Table>.<op>/<fingerprint>/<occurrence>` are held by tests, because a job begun before a change to them would write again.

## Slices

1. Built here: the rule above, on both engines and both database engines.
2. Filed: the record table in the first planned migration; removing a finished job's rows; a write inside a prompt's function; the same record for a request held for approval.

## Out of scope

A write to a file, and a `std.db` statement written as SQL. Each is a tool call and is answered from the journal; neither has a transaction to share with its record.
