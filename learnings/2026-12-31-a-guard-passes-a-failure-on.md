# A guard passes a failure on with `?` in a built program

A built program and a built library now run `?` in a `match` arm's guard, as `corvid run` does, when the `match` is on a name: `match found: Some(t) if parsed(t)? > 1 -> ...`. A failure in the guard ends the agent before any later arm is tried, and a guard that says no goes on to the later arms.

In a `match` on anything else, such as `match looked_up(name):`, `corvid build` still refuses the guard's `?`, and says to give the value a name first (`found = looked_up(name)`) and match on that.
