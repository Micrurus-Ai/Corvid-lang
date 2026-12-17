### Say what `corvid serve` keeps when it stops

**Why.** The start-up line "state is in-memory" was read by a tester as "your data is not saved" (readiness item 163). It meant sign-ins, approvals and held requests; table rows are always saved in the program's database.

**What changed.** The line names what it is about: "sign-ins, approvals and held requests are kept in memory and end when this server stops (set CORVID_SERVE_DATA_DIR to keep them)", and for a program that declares a table it adds "table rows are saved in the database either way". With a data directory it names the directory. The line is built by one small function with its own tests. An example's runbook that quoted the old line is updated.

**Tested.** Three unit tests of the line (no data directory, no table, a data directory). Two served-program test files that read the start-up output (8 tests) still pass. On Linux.

**Not tested.** The line was not read from a running server by eye. The unit tests were written with the change; the old wording is quoted in the tester's report.

**Both tiers.** A start-up line of `corvid serve`. A built server prints its own start-up lines; whether one of them has the same weakness was not checked here.
