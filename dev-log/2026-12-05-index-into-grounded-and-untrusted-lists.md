### An index into a grounded or an untrusted list or map

**The gap.** `tags[0]` on a `Grounded<List<String>>` and `pages[0]` on an untrusted list were refused by the checker ("expected `List`"), though a loop over either and a method on either were accepted. The only way to one item was to loop to it.

**The rule.** An index reads into a grounded or an untrusted list or map as into the value inside it, and what it reads carries the sources or the taint: the rule a field read and a loop item already follow. A map read is the wrapped `Option`: `Grounded<Option<V>>`. An item that is already grounded or untrusted is not wrapped twice.

**Checker.** One place: the index expression takes the wrappers off its target, types the read as before, and puts them back on the result. The proven-source analysis already counted an index into a grounded value as proven.

**Interpreter.** The index unwraps a grounded target and gives the read its provenance and confidence.

**Native.**
- An index with an untrusted target joins the operators and methods that are lowered on the plain type (`untainted_operation`), which the lowering and the native-ability scan both ask.
- An index into a grounded list gives the item the list's sources. The helper that does this (`give_sources`) is now the one a field read and a loop use too, instead of three copies of the same three calls.
- An index into a grounded map is refused by name, in the lowering and in the scan, and runs on the interpreter. Filed.

**Three tiers.** Backend: one retrieved item can be read and passed on with its sources. UI and assistant: the item is the same typed grounded value a field read gives, so what displays or forwards one needs no change; and an item read out of untrusted content still cannot reach a dangerous call.

**Alternatives.** A method (`tags.at(0)`) instead of the index was rejected: `list[i]` is already the one way to read an item, and a second spelling for wrapped lists would be a papercut. Dropping the wrapper on the read was never an option: it would launder sources and taint.

**Not in scope, filed.** A grounded or untrusted value as the index itself; an index into a grounded map in native code.

**Proof:**
- Checker: an untrusted item by index is handled like any untrusted value, is refused as a dangerous call's argument and is not plain; a grounded item may be returned as grounded, a map read is a grounded `Option`, and an index into grounded text is still refused.
- Interpreter: `tags[1].length()` on a grounded list joins a grounded sum.
- Native: a binary reads a text item and a number item out of grounded lists by index, and an item out of an untrusted list, with every allocation released.
