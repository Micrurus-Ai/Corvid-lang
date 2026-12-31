# A failure is passed on in a match arm

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built program runs `?` in a `match` arm and in either branch of `a if condition else b`.** A line such as `Some(t) -> Ok(parsed(t)? * 2)` made `corvid build` refuse a program that `corvid run` ran. Now a failure passed on there ends the agent and returns the failure, as on the interpreter. `?` in an arm's guard runs too, in a `match` on a name; in a `match` on anything else it is still refused, and says to give the value a name first.
