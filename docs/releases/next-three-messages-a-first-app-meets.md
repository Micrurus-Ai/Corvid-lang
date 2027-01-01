# Three messages a first app meets

## Fixed

- **When a table is not in its database yet, the commands to make it name your program** if they would not find it: `corvid migrate plan main.cor`, then `corvid migrate up --program main.cor`. Followed as they were written, they made the table in another database.
- **A table's method that does not exist is told the one you may have meant:** `Book.find(7)` is told `get`. It was told that `Book` is a type, and to call a prompt that returns one.
- **`database: sqlite` is shown how a `database` starts,** and so are `table`, `action` and `calc` with the wrong thing after them.
