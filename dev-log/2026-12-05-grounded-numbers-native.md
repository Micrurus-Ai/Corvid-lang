### A grounded number keeps its own sources in native code (grounded methods GM-4a)

In native code a `Grounded<Int>`, `Grounded<Float>` or `Grounded<Bool>` was a bare number, and its sources sat in one slot per thread: "the most recently made grounded number". The slot could not say which number it belonged to. A library that made two grounded numbers and returned the first handed its host the second one's sources, and arithmetic on grounded numbers inherited whatever was made last. This slice builds the [design](../docs/proposals/grounded-numbers-in-native-code.md): a grounded number is a small heap value, like every other grounded value, and the slot is gone.

**What changed:**
- **The value.** A grounded number is a reference-counted heap value whose 8-byte payload holds the number. Its sources are an attestation keyed by its pointer, in the map a grounded string uses, and the allocator forgets them when it frees the value, on final release and on a collector sweep alike.
- **Made** by a tool's or a prompt's grounded number result, by a number or boolean field read from a grounded record, and by a built-in method on a grounded text, record or list whose result is a number or boolean.
- **Read** where the program drops the sources: the checker's `Grounded<T>` to `T` coercions and `unwrap_discarding_sources()`. A condition on a grounded `Bool` is such a place.
- **Operators.** `first + second`, `count > 3`, `not found`, `row.text == label` and `total += n` gather each grounded operand's sources, run the operator on the plain values through the lowering it already has (checked arithmetic included), and make a new grounded number carrying every operand's sources in operand order. This is the contagion law, exact, in native code.
- **The library boundary.** An exported function returning a grounded number gives its host the number and a handle to that number's own sources.
- **The slot is removed**, with its three functions and the export `corvid_grounded_capture_scalar_handle`, so the wrong answer cannot come back. The field hook `corvid_grounded_field_of` went too: a field read gathers one source through the same three hooks a method and an operator use.

**Decisions:**
- **One list of what is handled, asked by two readers.** A missed place here would read a pointer as a number, which is memory corruption, not a wrong message. So `corvid_codegen_cl::grounded_number` lists every place a grounded number may be made and used, and anything else is refused by name. The native-ability scan asks it, and so does `compile_to_object`, so lowering never meets a use it does not handle and the two cannot disagree.
- **An operator binds its operands to names first**, as a grounded method does (GM-2), so the lowering can read each operand's sources from its name before the operator consumes it. No new IR node and no change to the ownership analysis.
- **A failed call makes no grounded number.** In a library, a held failure leaves zero bits; the unwinding path passes a null value through and nothing is allocated for it.

**Narrowed, each refused by name and on the roadmap:**
- A built-in method on a grounded number, such as `count.to_string()` (GM-4b).
- A grounded number inside another value: a record field, a list item, an `Option`, a `Result`, a stream (GM-4c).
- A grounded number as a tool parameter, an `approve` argument, a `match` subject or a parameter of an exported function.
- An operator whose result is a grounded number or boolean on a grounded value other than a number, a boolean or a text, such as comparing two grounded records.
- In a `match` arm or a lambda, where operands are not bound automatically, an operator on a grounded value that is not already a name.

**Found and fixed, older than this slice:**
- **A grounded record or list was never released.** The ownership analysis keeps its own list of which types are reference-counted, and it counted `Grounded<String>` but no other grounded type. So a native program that held a grounded record, such as a prompt's `Grounded<Decision>`, never freed it or the strings inside it. The new test's leak count found it (27 allocations, 25 released). The analysis now counts a grounded value as its plain type is counted, and the GM-2 test checks the leak count too. The second list itself is filed on the roadmap: it should be the lowering's rule, asked, not a copy.
- **No library could export a grounded number.** The hook that captured its sources was declared to the code generator with no return value, and the generated code read one, so the compiler panicked (`index out of bounds`). No test covered it. The panic was hiding the wrong sources described above; both are fixed together, because the declaration fix alone would have turned a build failure into a confident wrong answer.

**Proof:**
- A library makes two grounded numbers from two tools. Returning the first gives the host `(7, ["count_a"])`, where it gave `(7, ["count_b"])` before; returning their sum gives `(37, ["count_a", "count_b"])`.
- A native binary computes with grounded numbers from two prompts and a grounded record's fields: arithmetic, comparisons, `not`, a grounded boolean deciding a branch, a grounded number passed to an agent, shown to a prompt and returned by the entry agent. It runs with the collector at every allocation and the leak detector counting, and every allocation is released.
- The native-ability scan takes arithmetic, comparisons, `+=`, an agent argument and a prompt argument, and refuses a list, an option and a record field of grounded numbers by name.
- The runtime's merge test and the native-ability test are updated for the removed slot and the new reason.
