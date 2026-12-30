# A library no longer swallows a failure passed on in a match arm

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built library gave a wrong answer for `?` in a `match` arm whose value is a `Result`.** In `r = match found: Some(t) -> Ok(parsed(t)? * 2)`, a failure from `parsed` should end the agent and return the failure, as `corvid run` does. A library built with `corvid build --target=cdylib` or `staticlib` instead made the failure the arm's value and went on, so the agent returned what came after the `match`. Such a library is now refused, naming the arm and its `?`, as a built program already was. Rebuild any library that passes a failure on in an arm: it no longer builds until the arm is written another way, for example as `parsed(t)` matched in an arm of its own.
