# A table in memory is asked for a file

Readiness item 943, reproduced first: `corvid run` asked for a migration, `corvid migrate up --database :memory:` said it applied one, and `corvid run` asked again.

The start check now knows a database that is made empty each time it is opened (`:memory:`, or an empty location, SQLite's temporary file) and refuses it in words of its own, before any other missing table, since what they ask for does not help here. The words are in the runtime, so `corvid run`, `corvid serve`, the job workers and built programs say the same.

**Not done:** making the tables from the declarations at each start. That would run, and lose every row when the program ends without a word; a program that wants that has a list. **Left:** `corvid migrate up --database :memory:` still says it applied a migration.

**Tested.** On Linux: a new test runs one program with `corvid run` and as a built program, compares the words, does what they say and sees it run; the other start checks of both (8 tests in all); the runtime's 108 table tests. **Not tested by hand:** `corvid serve` and a job worker on such a program, which ask the same function; Windows and macOS. The full suite runs in CI.
