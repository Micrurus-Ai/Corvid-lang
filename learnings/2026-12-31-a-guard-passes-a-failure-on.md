# A guard passes a failure on with `?` in a built program

A built program and a built library now run `?` in a `match` arm's guard, as `corvid run` does: `match looked_up(name): Some(t) if parsed(t)? > 1 -> ...`. The matched value is worked out once. A failure in the guard ends the agent before any later arm is tried, and a guard that says no goes on to the later arms.
