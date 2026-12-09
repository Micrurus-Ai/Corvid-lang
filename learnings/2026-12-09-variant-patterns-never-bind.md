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

If the variant belongs to a type you imported from another file, you get the same error for now: imported variants cannot be named in a pattern yet. Until they can, match in the file that declares the type.
