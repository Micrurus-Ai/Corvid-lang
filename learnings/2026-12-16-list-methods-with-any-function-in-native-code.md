# A built binary runs `map`, `filter`, `any`, `all` and `fold` on any list

2026-12-16

A built binary ran these five methods only on a list of numbers. It now runs them on lists of text, records and the rest, with a lambda or a named function:

```corvid
agent main() -> String:
    mark = "!"
    names = ["ada", "bo"]
    loud = names.map(name -> name + mark)
    return loud[0] + loud[1] + names.filter(name -> name.length() > 2).length().to_string()
```

This answers `ada!bo!1` under `corvid run` and as a built binary. The interpreter always ran it.

Nothing changes in how a program is written.
