# 2026-12-02: A list parameter states its most items, so `@budget` can bound work over it

**What shipped.**
- **`len_between(min, max)` now refines a `List`'s item count**, as it already refined a `String`'s characters, on a parameter or a field: `docs: List<Document> where len_between(1, 100)`. There is no grammar change: the refinement already parsed after any type, and only the checker refused it on a list.
- **The cost analysis bounds a `for` loop or a fan-out over such a parameter at its maximum** (`param_lengths`, beside `param_bounds`), so `@budget` can pass or refuse a loop over a list a caller passes. A parameter the body rebinds bounds nothing, as with `between`.
- **Both tiers stop a call whose list is out of range,** with the same message: `` `names` is a list of 4 items, outside `len_between(1, 3)` ``. The interpreter's one rule (`refinement_breach_of`) and native code's check both measure the list through `Refinement::admits_length`, the length rule strings and lists now share. Native code reads the list's length word, and an unmatched type is no longer the only path a list took.
- **Docs:** the book's refinements section shows the budgeted loop, and the grammar comment and error help say `String` or `List`.
- **Tests:**
  - checker: a list takes the refinement and an `Option` does not;
  - cost: three items fit a $1.00 budget, fifty exceed it, and an unrefined list is unbounded;
  - parity: in range runs and too long stops, with the same message on both tiers.

**Decision.** One spelling, `len_between`, for "at most N" of anything with a length, not a new `length at most N` form. The roadmap item suggested that form; the existing refinement says the same thing, and the laws ask for one obvious way.

**Found and strengthened.** Native code's refinement check returned early for any type it did not handle. Allowing the refinement on lists without a native check would have let a compiled program run with a list the interpreter refuses. Lists are now checked on both tiers.
