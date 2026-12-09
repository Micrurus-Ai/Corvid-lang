# 2026-12-09: a failed `assert a == b` shows both sides

```corvid
test totals_add_up:
    assert total(2, 2) == 5
```

```
FAIL totals_add_up
  Failed: assert <expr> - assertion evaluated to false
      left:  4
      right: 5
```

This works for `==`, `!=`, `<`, `<=`, `>` and `>=`, with any values: numbers, text, records, lists, `Ok(...)` and `Err(...)`. Each side is evaluated once, so a call in an assertion still runs once.

An assertion that is not a comparison, such as `assert ready` or `assert a == b and c`, prints "assertion evaluated to false" as before. Split a combined assertion into one `assert` per comparison to see the values.
