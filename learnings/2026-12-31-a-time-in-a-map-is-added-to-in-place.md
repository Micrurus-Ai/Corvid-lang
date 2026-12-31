# A time in a map is added to in place

`spent["ana"] += lap` and `spent["ana"] *= 2` work on a map of durations, and `seen["ana"] += lap` on a map of instants. The key must already be there, as for any compound assignment to a map.
