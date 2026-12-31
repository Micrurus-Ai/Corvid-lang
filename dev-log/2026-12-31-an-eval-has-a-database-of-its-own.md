# An eval has a database of its own

Readiness item 941. `corvid test` gave each test and each eval of a file its own database; `corvid eval`, which runs the same evals, did not. So an eval that adds a row added one to a person's data on each run, and its result depended on what was there.

Both commands now call one function. What an eval finds under one it finds under the other.

**It changes what an existing eval does** if that eval read rows the application holds, or a table in PostgreSQL. The same eval already behaved so under `corvid test`. No example, recipe or reference application in this repository has an eval in a program with tables, so none is altered.
