### A grounded value read out of a list or a record keeps its proven source (checker)

An agent that returns `Grounded<T>` must return a value with a proven source on every path. The analysis that decides this knew a list of grounded items was grounded, and knew nothing about reading one back: `counts[0]` on a `List<Grounded<Int>>` and `tally.seen` on a record built from a grounded value were both "unproven", so returning either was `UngroundedReturn`. GM-4c-1 met this as soon as native code could store grounded numbers; it is the checker, so both tiers were affected.

**What changed:**
- An index into a grounded list, or a grounded map, is grounded.
- A record or variant built from proven sources is grounded, so a field read back out of it is.

**Found and fixed while doing it: one unproven item could be laundered by a proven one.** The rule for a list literal was "grounded if any item is". `[lookup(q), unverified()]` was therefore a grounded list, and a `for` over it took every item as proven, including the one from a tool that declares `Grounded<Int>` with no grounded effect. The rule is now "every item", and a record needs every argument to be a proven source or a literal, because the analysis works on names, not types, and cannot tell which argument is the field that is read.

**Narrowed:** a record built with a plain variable among its arguments (`Tally(label, n)` where `label` is a `String` local) is not counted as grounded, because the analysis cannot see that `label` is not a grounded field. Bind the grounded value to a name and return that, or build the record with a literal. Filed: give the analysis the checked types, so it asks about grounded-typed arguments only.

**Proof:** a checker test returns `counts[0]`, `tally.seen` and a sum of the two, and is refused for a mixed list, a mixed record and a list of unproven items. All 574 checker tests pass.
