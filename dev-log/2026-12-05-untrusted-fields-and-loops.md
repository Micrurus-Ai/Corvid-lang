### Fields of untrusted records, and untrusted loops in native code

Two gaps left after untrusted values gained methods, branches and loops.

**A field of an untrusted record was refused by the checker.** `card.title` on a `Tainted<Card>` was "no such field", so a record from an untrusted source could be passed along whole and nothing else. A field of an untrusted record is now untrusted: the taint flows into the parts of a value as it flows through an operator, a method or a loop. This is the rule grounded records got as GR-1, for taint.

**Native code could not loop over an untrusted list or read an untrusted record.** The loop's lowering matched a plain list and stopped with an internal error on anything else ("typecheck should have caught this"), and the field lookup knew records and grounded records only. Taint is a compile-time mark, so both now lower on the plain type.

**Found and fixed on the way: a `for` over a grounded list stopped native code with that same internal error.** Each item of a grounded list carries the list's sources, which native code does not attach in a loop yet. It is now refused by name, in the lowering and in the native-ability scan, so such a program runs on the interpreter instead of failing to build with a compiler-bug message. The widening is on the roadmap.

**Proof:**
- Checker: a field of an untrusted record is handled like any untrusted value, is refused as a dangerous call's argument, and is not a plain value.
- A native binary reads two fields of an untrusted record and loops over an untrusted list, using a method on each item. It prints 108, with the collector at every allocation and every allocation released.
