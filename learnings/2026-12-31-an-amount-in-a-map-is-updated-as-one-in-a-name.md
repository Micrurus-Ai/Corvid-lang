# An amount in a map is updated as one in a name

`totals["ana"] *= boxes` works for a map of `Decimal` amounts when `boxes` is an `Int`, and so do `+=`, `-=` and `%=`. A division is written with its rounding, in a map as anywhere.
