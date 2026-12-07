### A `match` on a grounded `Option` in a built binary (GO-1b, first half)

**Why.** GO-1 made a grounded `Option` a heap value in native code and refused every use it did not lower. The first thing a program does with an `Option` is `match` on it, and the only way to do that in a binary was to drop the sources first.

**What changed.** Native `match` tests the holder for `None` or `Some`. The payload `Some(x)` binds is grounded by the holder's sources, as a field read out of a grounded record is grounded by the record's, through the same `give_sources`. A payload that is grounded already keeps its own.

**Ownership.** A name a pattern binds is a view into the subject, which the `match` keeps alive, so nothing is retained for it. A bound number breaks that: a grounded number is a heap value, so the pattern has to make one. The `match` now keeps a list of what each arm's pattern made and releases it when the arm's body is done, and on the path where a guard fails, before the next arm is tried. The body takes its own reference to anything it keeps, as it does for every name it reads.

**Narrowed by refusing.** Inside `Some(...)` only a name or `_` is built. A literal or a nested pattern there would have to miss after a value was made; it is refused by name (`result_match::supports_match`, which the tier picker asks) and runs on the interpreter.

**Found and widened.** `to_json()` on a grounded number was refused natively, though the shared encoder's native reader already reads one. It is now allowed, and the test uses it.

**Three tiers.** AI and backend: a compiled service can branch on "found or not, according to this source" and keep the provenance on what it found. Frontend: nothing new.

**Proof.** `a_grounded_option_keeps_its_sources_found_or_not_on_both_tiers`, extended: a found number bound by `Some` is a grounded number with the record's sources, a found text keeps them, and a missing field and an empty list item take the `None` arm. Same JSON on both tiers, every allocation released. `a_method_on_a_grounded_option_is_refused_natively_by_name` holds what is still refused.

**Not covered.** No test has a guard on such a `match`, so the release on a failed guard is unexercised.
