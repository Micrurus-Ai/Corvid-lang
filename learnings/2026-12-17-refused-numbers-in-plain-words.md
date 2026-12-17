# A refused number is said in plain words

2026-12-17

A value typed into a form, a query string or a command-line flag that is not a number used to be refused as "`four` is not an Int". The person who typed it does not know what an `Int` is. Now it reads:

- "`four` is not a whole number", for an `Int`;
- "`99999999999999999999` is not a whole number this program can hold", for one too large;
- "`two` is not a number", for a `Float`;
- "`yes` is not `true` or `false`", for a `Bool`.

`corvid serve` and a built server say the same, because both read request text through one function. The JSON refusal a program reads keeps `expected: "Int"`; only the sentence changed.
