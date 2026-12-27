# A built program reads its arguments as `corvid run` does

This page is the record the next release's notes copy under "what is new" and "what to change". It is not a release's notes by itself.

## What is new

A program that `corvid build` makes, and `corvid run` when it picks native code, now read the entry agent's arguments by the rule the interpreter uses, and refuse them in its words:

- Every type a path segment or a query field takes is accepted as an argument: `Decimal`, `Duration`, `Instant`, `TimeZone`, `ZonedTime`, `Currency`, `Locale`, `Bytes` and a plain choice, as well as `Int`, `Float`, `Bool` and `String`. Before, a built program took only the last four, and `corvid build` refused the rest.
- A wrong number of arguments says which parameters the agent takes: ``error: agent `main` takes 2 arguments, `name`, `copies`, and 1 was given``.
- A refused argument names its parameter and says what to write: ``error: argument `copies` of agent `main` cannot be `three`: Write a whole number.``
- Both exit with status 1.

## What to change

This changes what a built program does.

- A wrong number of arguments now exits with status 1. Before, it exited with status 2. A script that tested for 2 should test for 1, or for any status other than 0.
- A `Bool` argument is `true` or `false`, as `corvid run --target interp` reads it. A built program used to accept `1`, `0`, `True`, `TRUE`, `False` and `FALSE` too, and now refuses them. Pass `true` or `false`.
- An `Int` argument with a decimal point, or out of range, is refused with the sentence that says so, as before but in the new words.
- The messages start with `error:` on both engines. A built program's used to start with `corvid:`.

## What did not change

`corvid run --target interp` reads arguments exactly as before. Only its words for a wrong count and a refused argument are new, the same words native code now uses.
