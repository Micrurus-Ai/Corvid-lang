### A grounded number assigned into a slot, in a built binary

**Why.** A record's field or a list's item can hold a grounded number in native code since 2026-12-05, but only when the record or list was built with it. Replacing it (`tally.seen = n`, `counts[0] = n`) was refused by name, so a program that updates a tally of sourced numbers ran on the interpreter only. Checked first: the interpreter runs it.

**What was built.** Nothing new in the lowering. Native field and item assignment is written over the slot's type, and a grounded number is a counted heap value like any other, so the slot releases what it held and keeps the new pointer, sources and all. The change is in the rule that says where a grounded number may appear: an assignment native code already knows how to make is no longer refused for holding one.

**Held by the test, not by reading.** I relaxed the rule and let the both-tier test, with its leak count under the collector, say whether the existing assignment handled the old value correctly. It did.

**Still refused by name:** a compound assignment (`+=`) of a grounded number into a slot, and a slot chosen by a grounded index. The rest of the roadmap item (list methods that compare items, `==` on a holder, a grounded number in a map, a grounded field of a grounded record) is unchanged.

**Three tiers.** Backend: one more ordinary program compiles. AI and frontend: nothing new.

**Proof.** A both-tier test replaces a field and a list item with a different grounded number and compares the JSON forms with their sources across tiers: the slot shows the new value and its source, the untouched item its own, and every allocation is released.
