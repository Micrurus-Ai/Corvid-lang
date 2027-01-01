# A type from another file is the type it names

Readiness item 715 listed seven places that ask "is this a record?" and know only a type of the same file. None had been tried with a program. Tried on 1 January, three were real faults, each found by running one program twice, with its types declared in its own file and imported:

- an action or a route that returns an imported error answered `422` where the case says `@status(404)`;
- a live page whose `browser state` holds an imported record or choice was answered `500`;
- `show_each` in an imported file stopped the whole page on the row it should have marked.

**Cause.** The lowered program had two spellings of one declaration. In the root file a type from another file stayed `Type::ImportedStruct`; inside an imported file the same type was `Type::Struct`. Each reader had to name both, and one that named one was silently wrong. Items 665 and 667 were the same gap, each found by a tester, and native code had already been given a rewrite of its own for it.

**Decision: one spelling, made where the program is lowered,** and not seven more arms. `remap_struct_type` gives `Type::Struct` with the id in the merged table, in every file. The reason it did not was that a signature could still name the module the type came from; nothing read that from the lowered program but two tests.

**What changes for a message:** the interpreter's conversion errors had a second copy of how a type is named, which said "struct" for a type of the same file and the name for an imported one. It is gone, and both are named as the program writes them.

**Found beside it:** the checker refuses an imported type in seven more places, each with a message that is not true: four in a connector, a record written with its fields' names, a method, and an adjudicator. Those are items 1215 to 1221, and are refusals, so no program is wrong without knowing.

**Left:** the arms for the other spelling in readers of the lowered program. They do nothing now and can go as each file is next changed; `imported_record.rs` is one.


**Tested.** On Linux: one server, with its types in its own file and imported, on `corvid serve` and as a built server, gives the same status from a route and from an action and draws the same page; a row an imported file cannot draw is marked on both engines; the tests of lowering, the interpreter, the driver's library, generated forms, the contract and WebAssembly. Each fault was seen first on the build of 31 December. **Not tested:** a connector's `on failure` and a tool's grounded record with an imported type, which were read and not run: the checker refuses the first (1215), and no program was found that reaches the second.
