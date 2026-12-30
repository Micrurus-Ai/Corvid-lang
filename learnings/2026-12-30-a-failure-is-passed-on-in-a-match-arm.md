# A failure is passed on in a match arm

A built program and a built library now run `?` inside a `match` arm and in either branch of `a if condition else b`, as `corvid run` does: a failure there ends the agent and returns the failure. Before, `corvid build` refused the program. `?` in an arm's guard, `Some(t) if parsed(t)? > 1 -> ...`, is still refused, naming the guard.
