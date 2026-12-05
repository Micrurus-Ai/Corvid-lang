### One rule for which types are reference-counted (native code)

The native code generator has two passes that must agree on which values live on the heap. The ownership analysis decides where a value gains and loses references. The lowering emits them. Each had its own list of reference-counted types, and the analysis's list was a hand copy that had drifted.

**What the drift cost:**
- **A grounded record or list was never released** (found and fixed for grounded values by GM-4a on 2026-12-05).
- **A tainted text held under two names was released twice.** Measured before this fix: a native program that reads text from an untrusted source, binds it to a second name and reads both stopped with `corvid_release on already-freed allocation`. A `Tainted<String>` is an ordinary string at run time. The lowering counted it; the analysis did not, so it added no reference for the second name, and the lowering released the same string at each use. This is a use of freed memory in a compiled program, in the path every untrusted input takes.

**The fix:** the analysis asks the lowering's rule (`is_refcounted_type_for`) and keeps no list. One rule, so a type the lowering learns to count is counted by the analysis the same day.

**Found and filed while writing the test** (the test had to be simplified twice to get past them):
- The checker refuses every built-in method on a tainted value (`page.to_upper()` is "unknown method on `Tainted<String>`"), the gap grounded values had until GM-1.
- Native code refuses `+` on a tainted text by name.

**Proof:** the new test holds a tainted text under two names and reads both, with the collector at every allocation and the leak count checked. It failed before the fix with the double release and passes after. The full native code generator suite passes with the shared rule.
