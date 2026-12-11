### The invention catalog's examples are compiled, and one import was wrong

**Why.** Market readiness item 78, third page. `docs/reference/invention-catalog.md` is the page the README sends a reader to for what each invention is. No test compiled its 46 examples, and 20 failed `corvid check` on their own.

**What the 20 were.**
- *Fourteen excerpts.* Each needs a declaration or two the page does not repeat. Ten use the same contexts as the same examples on the proof matrix; four are new (`score`, `http-read`, `imports`, `board`). Each compiles after its hidden context.
- *One wrong example.* The secrets example imported `"./std/secrets"` and `"./std/crypto"`. The standard library is imported as `"std:secrets"` and `"std:crypto"`. This is the same mistake the proof matrix had for `std:time`.
- *One example that is meant to fail.* The prompt-injection example shows a call the compiler refuses, and says so in its own comments, but was labelled as a program that compiles. It is now labelled `corvid-error`, which the test holds to: it must not compile.
- *Four fragments*, marked as such: three import a model file that is not in the repository, and one shows an `operation` outside its `connector`.

One output block with no language tag is now tagged as text.

**Result.** 41 of the page's 46 examples are compiled on every change and one is held to failing, where none was checked.

**Found.** The `corvid-error` label only asserts that a block fails to compile, not why. The injection example would still pass if it failed for a missing declaration. A label that names the expected error code would close that; filed with item 78.

**Proof.** `book_snippets_compile` passes with the page in its list. Each context was first checked with `corvid check` against its example.

**Not tested here.** The examples are compiled, not run. The three model-file examples are unchecked.
