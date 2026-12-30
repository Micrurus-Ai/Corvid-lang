# A function is written in a match arm

A built program now runs a function written in place, such as `(n) -> n > limit`, inside a `match` arm, an arm's guard, and either branch of `a if condition else b`, as `corvid run` does. Before, `corvid build` and `corvid check --native` refused the program.
