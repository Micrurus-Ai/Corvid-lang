# An eval has a database of its own

## What changed meaning

- **`corvid eval` never opens the application's database.** Each eval finds the declared tables with no rows, as it already did under `corvid test`.

| | Before | Now |
| --- | --- | --- |
| An eval that adds a row | added it to the application's data, on every run | adds it to a database that is gone when the eval ends |
| An eval that reads rows the application holds | read them | finds none: add what it needs in its own body |
| An eval that reaches a table in PostgreSQL | ran against the application's database | is refused, and says so |

**What to do:** look in your tables for rows your evals added. Give an eval that read the application's rows the rows it needs.
