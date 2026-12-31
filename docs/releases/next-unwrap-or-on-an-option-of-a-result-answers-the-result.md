# `unwrap_or` on an option of a result answers the result

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**`unwrap_or` on an `Option` that holds a `Result` gives a built program the right answer.** `found.unwrap_or(Ok(0))` was wrapped in a second `Ok` in a built program, so a `match` on it read the wrong value. It now gives what `corvid run` gives.
