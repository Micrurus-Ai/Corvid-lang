# A built binary runs lambdas over text, records and lists

2026-12-16

A built binary ran a lambda only when it was arithmetic on numbers. It now runs a lambda that takes, holds and returns text, records, lists and results, and one that gives nothing back:

```corvid
type View:
    html: String

calc recover(result: Result<View, String>, render_error: (String) -> View) -> View:
    recovered = match result:
        Ok(content) -> content
        Err(reason) -> render_error(reason)
    return recovered

agent main() -> String:
    mark = "!"
    return recover(Err("gone"), reason -> View("<p>" + reason + mark + "</p>")).html
```

Nothing changes in how a program is written, and the interpreter always ran these.

## Still refused in a built binary

Each is a compile-time refusal that names what it found; the program runs on the interpreter (`corvid run --target interp`).

- **A lambda bound to a name with no type written.** Write the type: `loud: (String) -> String = text -> text + "!"`. A lambda passed straight to a function takes its type from that function and needs nothing written.
- **`map`, `filter` and the other list methods with a lambda, on a list that is not numbers.** `names.map(name -> name + "!")` on a list of text is not built yet.
