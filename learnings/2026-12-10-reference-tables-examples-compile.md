# 2026-12-10: the tables reference's examples are compiled

Eighteen of the 24 examples in the [tables reference](../docs/reference/tables.md) are now compiled by a test on every change. Before, none was.

For contributors: an example that depends on declarations made elsewhere on the page can still be checked. Put the declarations in a hidden comment and name it on the example:

````markdown
<!-- corvid-context library
database library:
    engine: sqlite
    location: "library.sqlite"

table Shelf:
    key shelf: Int
    title: String
-->

```corvid in library
agent titles() -> Int:
    return Shelf.all().count()
```
````

The test compiles the example placed after that context. Use `corvid-fragment` only for something that is not part of a program at all.
