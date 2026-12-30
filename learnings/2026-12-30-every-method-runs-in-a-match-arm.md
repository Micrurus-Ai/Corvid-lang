# Every method runs in a match arm

A built program now runs any method native code runs inside a `match` arm, in an arm's guard, and in either branch of `a if condition else b`. Before, `names.join(", ") if wide else names.slice(0, 2).join(", ")` and similar lines made `corvid build` and `corvid check --native` refuse the program, though `corvid run` ran it. Building a map or writing a function in place inside an arm is still refused by name.
