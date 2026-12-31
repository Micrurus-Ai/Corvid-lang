# A time in a map is added to in place

Readiness item 1201. The checker kept a list of its own of what a map's item may be combined with, and times were not on it. Both engines ran the operator already.

**Decision.** A map that holds times asks `check_time_binop`, the rule every other place asks, so an operator added there is known here. What it gives must be what the map holds: `seen["ana"] -= other` on two instants gives a `Duration`, and is refused. The list stays for numbers, text and lists, where a map's item is read as an `Option` and the ordinary rule would see that.

**Tested.** The checker takes each operator on a map of `Duration` and of `Instant` and refuses the wrong ones by name (all 850 of its tests pass), and one program gives the same text on the interpreter and as native code. The build of 30 December refuses the same line. **Not tested here:** the full suite, which CI runs.
