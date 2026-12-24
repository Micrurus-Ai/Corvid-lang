# A loop over a range no longer builds a list

`for n in range(a, b)` now counts from `a` up to `b` without making the list of numbers first, on `corvid run`, `corvid serve` and in a built program. A loop can run over any range an `Int` allows, such as `range(0, 9223372036854775807)` with a `break`, and a long loop takes no memory for its numbers.

A range you keep as a value, such as `numbers = range(0, n)`, is still a list. A range no list can hold, or one too large for memory, is refused with a sentence that names it.
