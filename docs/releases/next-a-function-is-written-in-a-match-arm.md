# A function is written in a match arm

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built program runs a function written in place in a `match` arm, its guard, and either branch of `a if condition else b`.** Native code refused a line such as `Some(limit) -> label((s) -> s + limit.to_string(), "over")`, so `corvid build` refused a program that `corvid run` ran. `?` inside an arm is still refused in a built program, and says so in plain words: "passes a failure on with `?`".
