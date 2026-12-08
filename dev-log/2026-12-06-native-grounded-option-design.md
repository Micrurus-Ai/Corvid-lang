### The design for a grounded `Option` in native code

**Why.** Two roadmap items (an index into a grounded map, a grounded key into a map) and a refusal at the prompt boundary all stop at one fact found on 2026-12-06: native code keeps a grounded value's sources by its address, and a `None` is a null pointer. A missing key would lose the map's sources in a built binary while the interpreter keeps them.

**Decided** in [the proposal](../docs/proposals/native-grounded-option.md): where the static type is `Grounded<Option<T>>`, the value is always the option wrapper object, for `None` too, so there is an address to keep sources by. Plain options are unchanged. The wrapper is opened where the grounding is dropped, the one place the two layouts meet, as a grounded number is read out of its cell there.

**Rejected:** attaching sources only when `Some` (a missing key would be ungrounded on one tier, which is laundering); a side table keyed by variable or call site (the value moves, the address is what travels); refusing for good.

**Nothing built here.** Four slices, GO-1 to GO-4; GO-3 is the map read the roadmap asks for.
