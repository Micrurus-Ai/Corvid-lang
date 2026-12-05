### Designed: grounded numbers inside other values in native code (grounded methods GM-4c)

GM-4a and GM-4b made a native grounded number work wherever it stands alone. It is still refused inside another value. This entry records the design for removing that, written before any code. The design is in the [proposal](../docs/proposals/grounded-numbers-in-native-code.md#gm-4c-in-detail-designed-2026-12-05).

**What the code showed: "inside another value" is three problems.**
- **Storage is nearly free.** A grounded number is now an ordinary reference-counted pointer, and record fields, list items and variant payloads already hold such pointers. What is missing is the slot's type info and one layout rule: `Option<Grounded<Int>>` must be the nullable-pointer option, not the wide two-slot one `Option<Int>` is.
- **JSON is refused for every grounded value, not only numbers.** The native encoder's hook for a grounded value answers "native code keeps no provenance". That was true when it was written and is not now. So a native route cannot return a grounded string inside a record either. Filed as its own roadmap item.
- **Three consumers read a plain number:** a tool parameter, an `approve` argument, a `match` subject.

**Decision: three slices,** GM-4c-1 (storage), GM-4c-2 (the JSON form of a grounded value, for every grounded type) and GM-4c-3 (the consumers). Each has a different failure mode: a wrong layout, a wrong wire shape, a pointer read as a number.

**Decision: a parameter of an exported function stays refused by design.** A host calling a library has no sources to give, as the command line has none for an entry agent's grounded parameter.

**Alternatives rejected:** a side table of sources keyed by container and index (a second lifetime to get wrong); encoding a native grounded value without its sources (drops what the type promises).

**The three tiers:** GM-4c-2 is the slice the frontend gains from. A native server's grounded results then reach the UI in the shape the interpreter already sends, so the UI's source display needs no change. Recorded on the roadmap for the frontend session.
