# Text is added to by name in a built program

## Fixed

- **`said += line` on a `String`, by name or in a record's field, runs in a built program.** `corvid build` refused the whole program, saying it "uses place assignment", where `corvid run` ran it.
