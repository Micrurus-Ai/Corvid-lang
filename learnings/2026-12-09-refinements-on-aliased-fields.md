# 2026-12-09: a refinement works on a field whose type is an alias

```corvid
type Cents = Int

type Price:
    amount: Cents where between(0, 100)
```

This used to be refused ("requires an Int field, but the field is `Cents`"). An alias is the type it stands for, so the refinement is now accepted and enforced as it is on an `Int`:

- `Price(250)` is a compile error.
- `Price(n)` with `n` out of range stops the run where the record is built.

It also holds for an alias of an alias, for `len_between` on an alias of `String` or `List`, for parameters (`fn tip(amount: Cents where between(0, 20))`), and for an alias imported with `use`.

A refinement that does not fit the alias's target is still an error, and the message names the target type.
