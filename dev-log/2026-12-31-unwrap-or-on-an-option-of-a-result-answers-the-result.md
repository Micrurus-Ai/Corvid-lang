# `unwrap_or` on an option of a result answers the result

Found by the automated review on #1091, never answered until now. Native code lowers `unwrap_or` and `ok_or` on an `Option` through one function, which told them apart by their types: an `Option` in and a `Result` out was taken for `ok_or`, which wraps the payload in another `Ok`. `unwrap_or` on an `Option<Result<T, E>>` has those types too, so a built program answered `Ok(Ok(41))` where the interpreter answers `Ok(41)`, and a `match` on it read a pointer as the number.

## Confirmed

A parity test matches on `found.unwrap_or(Ok(0))` for `Some(Ok(41))`, `Some(Err("nope"))` and `None`. The interpreter answers `ok 41; err nope; ok 0`; before the change the built binary did not.

## What changed

The call site, which knows the method, says whether it is `ok_or`; the types no longer decide it.

## Tested

On macOS:
- The new parity test fails before the change and passes after, with nothing left unreleased.
- Every `unwrap_or` parity test passes.

## Not tested

Windows and Linux, which CI runs.
