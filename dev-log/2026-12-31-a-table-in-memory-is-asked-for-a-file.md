# A table in memory is asked for a file

Readiness item 943, reproduced first: `corvid run` asked for a migration, `corvid migrate up --database :memory:` said it applied one, and `corvid run` asked again.

The start check now knows a database that is made empty each time it is opened (`:memory:`, or an empty location, SQLite's temporary file) and refuses it in words of its own, before any other missing table, since what they ask for does not help here. The words are in the runtime, so `corvid run`, `corvid serve`, the job workers and built programs say the same.

**Not done:** making the tables from the declarations at each start. That would run, and lose every row when the program ends without a word; a program that wants that has a list. **Left:** `corvid migrate up --database :memory:` still says it applied a migration.
