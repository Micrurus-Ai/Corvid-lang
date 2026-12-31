# Text is added to by name in a built program

Found while writing a test for another fix: a program with `said += classify(...)` was refused by `corvid build`.

## What was wrong

Native code took `+=` on a number, an amount and a time value, and not on text. The operator is common, and the refusal is of the whole program.

## Decision

`said += line` is rewritten as `said = said + line` before ownership analysis, by the pass that already does it for amounts (`scalar_compound`). A record's field goes the same way, its right side first. Nothing in the lowering is new: adding two texts and rebinding a name were native.

## Not done

`rows.names[0] += "x"` and `bill.rows[0] = 4`, where a path goes through a list, are still refused by name. Filed as 1213.

## Tested

On Linux (WSL), on both engines, with the leak check: text added to by name in a loop, to itself and after a copy was kept, and in a field of a record's record whose right side changes the same field. Before the change `corvid build` refused such a program ("program uses place assignment"), tried on two programs. The other tests of compound assignment (11), the code generator's own (88) and those of what native code runs (81).

## Not tested

Windows and macOS before the pull request's own run. The browser build, which still refuses it.
