# Three messages a first app meets

Found by writing an ordinary app from memory, to compare it in one file and in two. Each message sent the writer the wrong way.

- **`corvid run` on a program that is not a project's `src/main.cor`** said to run `corvid migrate plan` and then `corvid migrate up`. The first stopped, for want of a program. The second made the tables in `target/corvid.sqlite`, a database the program never opens, and said so as a success. The commands name the program now: `corvid migrate plan main.cor`, `corvid migrate up --program main.cor`. They are said without it where they find the program themselves, and by a built server, which has no source to name.
- **`Book.find(7)`**, of a table, was told that `Book` is a type and not a value, and to "call a tool or prompt that returns one". It is told that `Book` has no method `find`, and asked whether `get` was meant. The words of other libraries are known: `create`, `update`, `remove`, `filter` and the like, and `Book.count()` is told `all().count`.
- **`database: sqlite "books.db"`** was told that the name `database` was found where a declaration was expected, "such as ... `database`". It is shown the first line such a declaration has. So are `table`, `action` and `calc`, which are words of a declaration only with the right thing after them.

**Left:** `corvid migrate up` with no program, outside a project, still uses `target/corvid.sqlite`. Its help says so, and a program with no `database` block keeps its stores there.

**Tested.** On Linux: eight methods a table does not have and four first lines, each with the whole message; the commands for a project's own program, another file of it and a file with no project; the start checks of `corvid run`, `corvid serve`, built programs and built servers, and the `corvid migrate` tests; the parser's and the checker's tests. **Not tested:** the commands on Windows paths, and PostgreSQL, whose refusals go through the same function.
