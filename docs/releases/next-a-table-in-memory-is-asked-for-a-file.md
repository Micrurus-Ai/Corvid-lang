# A table in memory is asked for a file

## Fixed

- **A program whose table is in a database kept in memory (`location: ":memory:"`) is told what would help:** give the database a file. It was told to plan and apply a migration, which reported success and changed nothing. Such a program did not start before either.
