### The proof matrix's examples are compiled, and two of them were wrong

**Why.** Market readiness item 78. `docs/reference/inventions.md` is the page that says, for each invention, "here is the command and the example that proves it". No test compiled its 29 examples, and 17 failed `corvid check` on their own.

**What the 17 were.**
- *Twelve excerpts.* Each needs one or two declarations the page does not repeat: a `Receipt` type, a `classify` prompt, three named models. Each now has a hidden context above it and compiles.
- *Two wrong examples.*
  - The standard-library example imported `"./std/time"` and `"./std/random"`. The standard library is imported as `"std:time"` and `"std:random"`; the relative paths resolve to nothing.
  - The Contract Closure example returned a `Secret` from a route, and the text under it says "`corvid check main.cor` — ok, the source compiles cleanly". It does not: a route's response cannot hold a `Secret`, a refusal added after the page was written. The route now returns a `String`, which is what the example is about (the caller is checked before the handler runs), and the claim under it is true again.
- *Three fragments*, marked as such: an `eval` body that uses a value it never binds, an `operation` shown outside its `connector`, and one line of a block.

One output block with no language tag is now tagged as text.

**Result.** 26 of the page's 29 examples are compiled on every change, where none was.

**Decision.** A context sits directly above the example it serves, with a name that says what it supplies (`receipt`, `three-models`). The tables reference uses two page-wide contexts because its examples share tables; here each example stands alone.

**Proof.** `book_snippets_compile` passes with the page in its list. Each context was first checked with `corvid check` against its example. Before the change, the 17 failed one by one; the two wrong examples failed for the reasons above, not for missing context.

**Not tested here.** The examples are compiled, not run. The page's commands (`corvid tour --topic ...`) are checked by other tests, not by this change.
