# The REPL takes a record apart

A destructuring line now works at the REPL, and the names it binds are there on the next line:

```corvid
>>> Point { x, y: down } = Point(40, 2)
>>> x + down
42
```

It used to stop with a parse error at `=`.

`corvid run` and a built program take a record apart by the same rule: each name is read from the value as `value.field` reads it, so a name taken from a grounded record is grounded by the record's sources on both.
