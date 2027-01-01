# A first app's mistakes are told what to write

## Fixed

- **A name in a route's address, and `body` or `query` in a route that declares none, are told where the value is** or what to write on the route's first line.
- **A route whose first line is wrong is told once,** and the routes after it are read.
- **A table used by its name alone is told how its rows are read** (`E0620`, where it was `E0205`), and a field read from an `Option` is told to open it first.
- **A test's name in quotes, a tool with a body and a field with a value of its own** are told how Corvid writes them (`E0065`).
- Messages about queries show a function as `s -> ...`. They showed `fn (s) -> ...`, which the compiler warns about.
