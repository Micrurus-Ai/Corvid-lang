# `not_blank` in a built program

`corvid build` now builds a program that uses `where not_blank`. Blank text stops a built program with the same sentence `corvid run` gives:

```
type Ticket:
    subject: String where len_between(1, 80) and not_blank
```

`Ticket("   ")` stops both with `` `Ticket.subject` must be len_between(1, 80) and not_blank, but this value is "   " ``. Both tiers count every kind of white space as blank, including a no-break space.

A calc used as a rule is still refused by a native build, by name.
