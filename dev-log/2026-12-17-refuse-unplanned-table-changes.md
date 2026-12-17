# A change the migrations do not hold stops the SQLite server

Changing a ticket's customer from text to a number could pass migration
status and fail only on a read. The live table still had a customer
column. The checked-in files still matched the history of applied files.

Reuse the planner's comparison on an in-memory copy of that history.
Checking SQL types separately would repeat the conversion rules and
miss changes to models and indexes. Keep the live presence check first
so an unapplied migration still gets the missing table or column message.
Keep the result of applying pending files visible even when the program
has further changes.

The four new cases in `serve_missing_tables` failed before the fix and
passed after it. They cover up, status, startup and a pending migration
followed by a change that can be planned. The workspace check with tests,
451 binary unit tests and 41 CLI integration tests passed. These include
Postgres planning on an empty scratch database, rollback and refusal of
a nonempty scratch database.

On Postgres, only plan has a scratch database. A manual check confirmed
that up and status still report the file history and serve still starts
after a column type change. There is no replay on the live database.
The built server and the full workspace test suite were not tested.

Review caught a second case. With two databases and tables in only one,
the planner wrote a flat history and the runner looked in a subdirectory.
All commands now use the runner's layout, counting even a database with
no tables. A fifth regression failed on the first revision and passed
afterwards, including a real HTTP read after planning, up and status.
All 42 integration tests in the same nine targets passed.
