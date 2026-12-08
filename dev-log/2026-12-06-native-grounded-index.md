### A grounded index in a built binary

**Why.** A number that came from a source can choose which item of a list is read (`tags[rank]`). The item then depends on that source, so it carries the index's sources, after the list's own. The interpreter did this since 2026-12-05; a built binary refused the program by name. Checked on the interpreter first this time: the gap is native.

**What was built.** The native index reads the number out of the grounded index and gathers sources for the item: the list's when the list is grounded, then the index's, the order the interpreter records. A text item is itself with the sources; a number item becomes a grounded number. The native rule for where a grounded number may appear now admits an index into a list of plain items.

**Decision: gather from the index value directly.** A grounded operator gathers its operands' sources from names the expansion binds for it. An index holds its grounded number in hand for the whole read, so the sources are taken from it there and no name is needed.

**Looked at and not built.** The item beside this one, an index into a grounded map, answers with an `Option`. Native code keeps sources by a value's address and a `None` has none, so a missing key would drop the map's sources where the interpreter keeps them. That needs a decision on how a grounded `None` is held; the roadmap item now says so. A grounded key into a map waits on it.

**Three tiers.** AI: provenance follows a value chosen by a model's number, in a compiled service as in the tested program. Backend: one more program that no longer falls back to the interpreter. Frontend: nothing new.

**Proof.** A both-tier test builds a record from three reads (a grounded list, a plain list, a list of numbers, each by a grounded index) and compares its JSON form, sources included, across tiers, with the leak count: `chosen` carries the list's source then the index's, `picked` the index's alone.
