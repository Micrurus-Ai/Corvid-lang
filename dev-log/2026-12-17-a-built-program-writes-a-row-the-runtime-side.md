### A built program writes a row: the runtime's side

**Why.** The second step of native tables (issue #735), after reading a row: `insert`, `add`, `save` and `delete` in a built program. A write does more than a read on the interpreter. It names the changed row for live subscriptions and, in a reversible action's run, records the change so it can be undone. A built program that skipped either would leave a watching page stale and make an action impossible to undo, with nothing said.

**What changed.**
- Two moves out of the interpreter, each its own commit with no change in behavior: the row's live key, formed in one place (`tables::live_key_text`, with `DeclaredTable::live_key` from a row's public JSON), where the interpreter and the live subscription code had each formed it; and the change log's record of a write (`DeclaredTable::record_write`, from the rows' public JSON), which the interpreter now calls.
- `corvid_table_insert`, `corvid_table_add`, `corvid_table_save` and `corvid_table_delete`, through the runtime's own writes, recorded and replayed as `table:<Table>.<op>`. Each answers the type the checker gives it: `Result<Row, Conflict<Row>>`, with the conflict's case and row in their public form, except `add` on a table with no `unique` rule, which answers the row, as the interpreter does.
- `add`'s field rules are held by each tier's caller before the call, with the check that tier uses for every other refined value. Settled with the session that owns native code, which found the gap.

**Tested.** Six unit tests against a real SQLite file: each write's answer and its conflicts (`Taken`, `Changed` with the row stored now, `Deleted` with no row); `add` numbering rows and refusing a wrong count of values; a reversible run recording an insert and a save with the key, the row before and the revision reached. For the moves: the runtime's table tests (66), and the undo, commit-feed and shared-commit tests in the command and driver (15), unchanged. On Linux.

**Not tested here.** The entry points called from native code: the other session's both-ways test, with each conflict and a value outside its rule given to `add`, is that proof and lands with its side. Postgres. Writes inside `atomic:`, which native code refuses.

**Both tiers.** The runtime's part of the native half. The feature is done when the code generator's side is on main too.
