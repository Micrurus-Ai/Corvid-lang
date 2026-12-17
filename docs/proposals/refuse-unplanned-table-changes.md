# Catch a changed column before the first read

A desk saves a ticket with `customer: String`. Change it to `customer: Int`.
Planning already explains why the stored names cannot all become numbers.
The other commands must give that same reason before claiming success.

One change covers the CLI. Split the comparison from writing the file.
Replay the checked-in history in scratch storage, ask the existing table,
embedding and index planners, and keep both the explanations and the SQL
that passed the scratch checks. Only plan may write it. Checking live column
types separately would duplicate the conversion rules and miss indexes.

For each SQLite database with a program, compare after up applies pending
files and before status reports success. Keep file drift and live missing
table or column diagnostics first. Serve checks the conventional migration
directory before listening. The comparison covers the files, so it cannot
detect every manual change to the live database. A database path alone
supplies no declarations. Postgres planning still needs an explicitly named
empty scratch database. Never replay a history on the live connection.
Adding scratch options elsewhere and changing the built server are separate work.

Prove the refusal with a saved row and the real CLI. Check a change that can
be planned as well, including recovery after reviewing and applying it.

Count every declared database when choosing the directory, even one
with no tables. Share that choice with the migration runner so planning,
applying and serving all use the same history when only one database
has tables. A database with no tables needs no plan.
