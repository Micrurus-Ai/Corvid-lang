# A first app's mistakes are told what to write

Forty-five mistakes of a first app, with routes, tables, prompts, tools and tests, were tried on the build of 31 December, after the sixty of the language itself (`E0065`). These sent the writer nowhere, or wrong:

- `return name` in a route at `/hi/{name}`, and `body` or `query` in a route that declares none: "undefined name". Each is told where the value is, or what to write on the route's first line.
- A route whose first line is wrong was followed by two errors for its own body. Its body goes with it now, as an `identity` block's items already did, and the next route is read.
- `for book in Book:`: "`Book` is a type, not a value", and to call a prompt that returns one. A table is told `Book.all()` (`E0620`).
- `Book.get(1).title`: "use `.field` only on values of a user-declared `type`". An `Option` is told to be opened first.
- Seven messages gave a lambda as `fn (s) -> ...`, the form the compiler warns about.
- A test's name in quotes, a tool with a body, a field with a value of its own, and `schedule daily`.

**Left:** `${name}` and `{{name}}` in a prompt are the name's value with the marks around it, and say nothing; and a setting such as `temperature:` inside a prompt is told only that a template was expected.

**Tested.** On Linux: each mistake with its message, and the line each message says to write, compiled; three wrong first lines of a route, each told once with the next route read; the parser, the resolver, the checker, the language server, the playground's checker, the error reference and the check of messages. **Not tested:** how the editor draws them.
