# `unwrap_or` on an option of a result answers the result

`found.unwrap_or(Ok(0))` on an `Option<Result<Int, String>>` now gives a built program the same `Result` the interpreter gives. Before, the built program wrapped it in a second `Ok`, so matching on it read the wrong value.
