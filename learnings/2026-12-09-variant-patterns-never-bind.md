# 2026-12-09: a misspelled variant no longer matches everything

```corvid
return match colour:
    Redd -> "red"
    _ -> "other"
```

This used to compile, and `Redd` matched every colour. It is now an error:

```
E0328: `Redd` is not a variant in scope; did you mean `Red`?
```

In a pattern, a name that starts with a capital letter tests for a variant. A name that starts with a lowercase letter binds the value, and `_` matches anything.

A variant of a type you imported with `use` is in scope with the type: see [a sum type you import brings its variants](2026-12-09-imported-variants.md).
