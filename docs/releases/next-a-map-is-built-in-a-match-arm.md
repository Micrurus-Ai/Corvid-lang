# A map is built in a match arm

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built program builds a map in a `match` arm and in either branch of `a if condition else b`.** Native code refused a line such as `Some(name) -> {name: count}`, so `corvid build` refused a program that `corvid run` ran. A function written in place inside an arm, such as `(n) -> n > 0`, is still refused, and says so.
