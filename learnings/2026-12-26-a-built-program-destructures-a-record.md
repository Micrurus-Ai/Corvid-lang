# A built program destructures a record

`corvid build` now builds a program that takes a record apart into names. The built program gives the same answers as `corvid run`.

```corvid
Decision { refund, cost, priority: urgency, .. } = decision
Money { amount, currency } = cost
```

Name each field you want, rename one with `field: new_name`, and write `..` for the fields you leave out. A field that is itself a record is taken apart with a second line.

A name taken from a grounded record is grounded by the same sources, on both engines, so it can be passed where a `Grounded<...>` value is required.
