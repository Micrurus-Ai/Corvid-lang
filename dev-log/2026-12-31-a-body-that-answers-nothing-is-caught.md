# A body that answers nothing is caught

## What it is

An agent declared `-> String` whose last line was a `match` without `return` passed `corvid check`. A call of it was handed nothing: `corvid run` stopped in the caller with `expected Int, Float, String, or List, got String and Nothing`, and native code compiles the end of such a body to a trap, which ends the program with no message (read in the code, not run). It was found through a test of our own that made the mistake.

## Decisions

- **A body with no `return` at all is an error, E0276.** No call of it can work, so by [the stability page](../docs/stability.md) refusing it is a fix. When the last line is a value, the help says to write `return` before it: that is the usual mistake.
- **A body that returns on some paths and can reach its end on another is a warning, W0217, that stops compiling later.** The compiler cannot see that a path is never taken, and such a program is correct and compiled until now.
- **A `?` counts as a return.** It hands an `Err` or a `None` back from the body, so a body with no `return` that is only ever left through one is warned about and not refused. The first version of this change refused it; the review of the pull request found that.
- **Whether the end is reached is read from the flow the checker already follows** for names with no value (`value_before_read.rs`), so `while true` without a `break`, and an `if` whose two sides return, end no path.
- **An error that only follows from a line that does not parse is not shown in the playground either.** `corvid check` left such errors out and the browser's checker did not, so it now said "this ends without returning" of a body whose `return` line could not be read. The pull request's own run found that. The rule is moved from the driver to `corvid-syntax` (`broken_declarations`), and both read it there.
- **The last value is not returned by itself.** Rust does that, and it would have made the program right. A reader would then have to know which last line is an answer and which is not, and Python, whose shape Corvid has, does not do it.

An `-> Nothing` body and a stream end where their body does, as before.

## Tested

On Linux:

- the 830 unit tests of `corvid-types`, five of them new. No older test had to change.
- the 381 unit tests of `corvid-driver`, with the error reference holding the two new rows; those of `corvid-vm`; and `upgrade_preview.rs`.
- `corvid check` over the 320 programs in `examples`, `std`, `benches`, `docs`, `tests` and `sdk`, those under `should_fail` left out: neither message is given for any of them.
- the browser's checker and the compiler give the same errors for three more programs with a line that does not parse, one of them with an import; the tests of `corvid-browser` and `corvid-syntax`.
- by hand: a build from before the change accepts a last line that is a `match`, one that is a value, and an `if` with no `else`; this one refuses the first two and warns about the third.

## Not tested

A built program that reaches such an end. The rest of the suite, before the pull request's own full run. Windows and macOS.
