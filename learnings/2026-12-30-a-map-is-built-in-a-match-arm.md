# A map is built in a match arm

A built program now builds a map inside a `match` arm, in an arm's guard, and in either branch of `a if condition else b`, as `corvid run` does. Before, `Some(name) -> {name: count}` made `corvid build` and `corvid check --native` refuse the program. Writing a function in place inside an arm, such as `(n) -> n > 0`, is still refused by name: native code runs it outside an arm, not yet inside one.
