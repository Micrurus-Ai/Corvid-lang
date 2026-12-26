# An undeclared alias in an expression is reported once

A name before a dot that nothing declares is now reported once, with the error that points at the fix.

Where only a module can have the member, the error is the missing import. That is a capitalized member, which names a type, a variant or a constant, and the module of a `mock`:

```corvid
calc total(x: Int) -> Int:
    shade = other.Red          # also other.Shade(x), other.LIMIT
    return match x:
        other.Red -> 1         # a variant in a pattern
        _ -> 0

mock other.lookup(id: String) -> String:
    return id
```

Each use of `other` gives "no import alias `other` in scope; check the `import` statements at the top of the file" (E0304), whose help says to add `import "./path" as other`. Before, the expressions gave "undefined name `other`" (E0301), which did not say an import was missing; checked alone, the pattern said the imports were not read, when the file imports nothing.

Where the member is lowercase, the text reads the same whether the name was meant as a module or a value, so it stays "undefined name" (E0301):

- `other.thing(x)` and `point.area()`: one error, and its help says "if `other` is a module, add `import "./path" as other` at the top of the file".
- `point.x`: one error, with no help, as before.

An alias whose import failed is still explained only by the import's own error.
