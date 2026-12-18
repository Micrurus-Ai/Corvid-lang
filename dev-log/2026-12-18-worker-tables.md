# Check tables before a worker takes work

Both commands started with a missing table, and the scheduler wrote a
manifest. Both tests reproduced this before the change. The worker now
uses the server's startup check with the command's own name and the
runtime that will execute its jobs. Checking before selecting a runner
also covers native jobs and avoids building a runner for an invalid
database. Checking inside each job would spend retries on the same error.

The worker tests passed for both commands on both job settings. They
cover a missing SQLite table, starting after migration, and a missing
column. No PostgreSQL instance was used. A directly invoked single-job
binary bypasses this check. That separate case stays on the backend
roadmap for the native runner owner.

The workspace check and 1,147 CLI tests passed. The default suite skipped
one Playwright test. Only the deliberate corpus fixture disagreed.
