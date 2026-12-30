# Adding a query can need a migration

Corvid works out which index each query needs. When you add a query that needs a new one, plan and apply a migration before you start the program: `corvid migrate plan`, then `corvid migrate up`. Until then the program does not start, and names the table, the columns and the route. See [tables](../docs/book/20-tables.md).
