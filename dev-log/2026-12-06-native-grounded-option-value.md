### A grounded `Option` in a built binary keeps its sources, found or not (GO-1)

**Why.** Native code keeps a grounded value's sources against the value's address. A plain `None` is a null pointer, so it has none. The plan for this ([a grounded `Option` in native code](../docs/proposals/native-grounded-option.md)) was written to unblock a read out of a grounded map. Building it showed the gap was already shipping.

**Found.** A native binary compiled `row.note`, an optional field of a grounded record, as a plain option, and attached the record's sources to the payload's pointer. When the field was `None` there was no pointer, the attach did nothing, and the sources were gone with no error. The interpreter keeps them. The same held for an optional item read from a grounded list. "Not found, according to this source" came out ungrounded on one tier only.

**The design.** A `Grounded<Option<T>>` is always a small heap value whose one slot holds the plain option unchanged. That is exactly the layout a `Some` of `Option<Option<T>>` already has, so the holder reuses that wrapper's type information, destructor and trace. Nothing is added to the allocator, and a plain `Option<T>` is untouched.

Alternatives considered:

- *A `None` tag inside the existing option wrapper* (the proposal's first wording). It changes the wrapper every plain `Option<Int>` uses, and every reader of it, for the sake of the grounded case.
- *Sources on the payload when `Some`, none when `None`.* What the code did. Wrong, as above.

**One place makes it.** Every native path that lifts a plain value to a grounded one ends in `attach_gathered_sources`. An `Option` is now put in its holder there, so a field read, an item read, a loop over a grounded list and a grounded method's answer all agree without a case each.

**Refused by name, not degraded.** Two layouts for one type constructor is the risk. `grounded_option::unsupported_grounded_option_use` lists the uses that are lowered as a holder (bound, returned, passed to and from an agent, chosen by a `match` arm, `to_json()`, sources dropped) and refuses every other by name. The tier picker and `compile_to_object` both ask it, so they cannot disagree, and the interpreter runs what is refused. GO-1b widens it: a `match` on one, its methods, `?`, and storing one.

**Its JSON.** The shared encoder's native reader learned the holder, so `to_json()` writes `{"value": null, "sources": [...]}` for a grounded `None`, the interpreter's form.

**Three tiers.** AI: a lookup in what a retrieval returned keeps its provenance in a compiled service, found or not. Backend: `Grounded<Option<T>>` crosses agents natively. Frontend: the JSON form is the one the interpreter already serves.

**Proof.** `a_grounded_option_keeps_its_sources_found_or_not_on_both_tiers`: a missing field, a found number, a value passed through an agent, a found and an empty item of a grounded list, and the option read where its sources are dropped. Both tiers write the same JSON and the binary releases every allocation. `a_match_on_a_grounded_option_is_refused_natively_by_name` holds the refusal. The other grounded both-tier tests in the file pass unchanged.

**Not proven.** I could not show the old binary dropping the sources by running it: the only compiler binary on hand was older than the checkout. The finding rests on reading the old code path (`attach_heap_attestation` leaves a null pointer alone) and on the new test. A method on a grounded value that answers an `Option` takes the new path too, but none compiles natively yet, so that case has no test.
