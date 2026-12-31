# A library answers a failed step on an item with an error, and keeps its host running

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed

**A built library ended the program that loaded it when one of these failed inside a call:**

- a step on a list's item or a map's value, such as `laps[0] /= 0` on a `Duration`, or `totals["ana"] *= big` growing a `Decimal` past 38 digits;
- arithmetic on grounded numbers, such as a grounded `0.5` divided by a grounded `0.0`.

`corvid run` stops each with an arithmetic error. A library is meant to answer that call with a runtime error and go on serving the next one, and it did so for the same operation written on a plain value. For these cases it ended the host process instead. Each is now the call's runtime error, in the words `corvid run` uses, and the next call runs.

**What to do:** nothing.
