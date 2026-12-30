# A function is written in a match arm

A built program now runs a function written in place, such as `(n) -> n > limit`, inside a `match` arm, an arm's guard, and either branch of `a if condition else b`, as `corvid run` does. Before, `corvid build` and `corvid check --native` refused the program.

`?` inside an arm of a built program is still refused. The refusal now says the arm "passes a failure on with `?`", where before it said only that the arm "holds an expression". A library built from the same source runs it.
