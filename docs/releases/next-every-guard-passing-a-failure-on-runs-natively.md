# Every guard that passes a failure on runs natively

## Changed

**`corvid build` builds a `match` with any number of guards that pass a failure on with `?`.** It used to refuse more than four ("native code runs at most 4"). `corvid run` always ran them, and the built program now gives the same answers.
