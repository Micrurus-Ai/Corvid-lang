### The proven-source check reads which fields can hold a grounded value

An agent that returns `Grounded<T>` must return a value with a proven source. Since earlier the same day, a field read back out of a record built from proven sources counts as proven. That rule asked that **every** argument of the record be a proven source or a literal, because the analysis works on names and could not tell a grounded field from a plain one. So an ordinary record was refused:

```corvid
label = q + "!"
tally = Tally(label, lookup(q))     # `label` is a plain String variable
return tally.seen                   # was refused: UngroundedReturn
```

**What changed:** the analysis reads the record's declaration. A field whose written type can hold a grounded value must be given a proven source; a field of a plain type is not asked. "Can hold" follows declared types: `Grounded<Int>`, a list or option of one, and a declared record or sum type one of whose fields can.

**What stays strict:**
- A plain field does not vouch for a grounded one: `Tally(label, unverified())` is still refused.
- A field of a declared type that holds a grounded value is asked: an unproven inner record does not ride in on a proven outer one.
- A type the file does not declare (an import) falls back to the earlier rule: every argument proven or a literal.

**Proof:** the checker test for reads out of lists and records gains an accepted case (a plain variable in a plain field) and two refused ones (a plain field beside an unproven grounded field, and an unproven inner record). All checker tests pass.
