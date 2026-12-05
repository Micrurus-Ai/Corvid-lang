# 2026-12-05: a record with a plain variable in it can carry a proven source

An agent that returns `Grounded<T>` can now return a field of a record that was built with ordinary variables in its plain fields:

```corvid
label = q + "!"
tally = Tally(label, lookup(q))
return tally.seen                  # accepted: `label` is a plain String field
```

Before, every argument of the record had to be a proven source or a literal, so this was refused. The compiler now reads the record's declaration: only fields that can hold a grounded value need a proven source.

A record imported from another file still needs every argument proven or a literal.
