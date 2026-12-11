### Every page a reader learns from has its examples compiled

**Why.** Market readiness item 78, the rest of the reference and the migration guide. After the tables page, the proof matrix and the catalog, nineteen reference pages and `docs/migration/from-python.md` were still outside the test that compiles examples. The launch check's gate "every page with examples is in the test" could not pass until they were in it.

**What was found.**
- *The cryptography reference imported the standard library by a relative path in five examples* (`"./std/secrets"`, `"./std/crypto"`). The path resolves only from this repository's own root. For a reader's project it is `"std:secrets"` and `"std:crypto"`. All five are corrected and compile.
- *Four examples lacked an import a reader needs.* The webhook verifier in the cryptography reference used `secret` without importing it; two HTTP connector examples used the `http_egress_post` effect without importing it; the grammar's size editor used `ui` without importing it. Each now shows its import.
- *The migration guide's three examples were not Corvid.* The first gave a tool a body, `@host.payment.refund(...)`, which is not syntax the language has. The second declared an agent with no return type and used a name it never bound. The third was three bare statements. All three are rewritten as programs that compile, and the two refusals the guide promises were checked with them: removing the `approve` is refused (E0101), and passing a model's answer where a grounded value is expected is refused (E0208).
- *Four excerpts* compile after a hidden context (the exported ABI, action runs, typed JSON, and the migration guide's `approve`).
- *Fragments, marked as such:* the local-models page's ten examples, each of which imports a model file that is not in the repository; the lexer rules' three, which show how lines are joined and are not whole programs; two package imports that need a registry; and single statements on five pages.
- *Six output blocks* had no language tag and are tagged as text.

**Result.** The launch check's gate passes: 54 pages are in the test. Across the reference and the migration guide, 135 examples are compiled on every change and one is held to failing; 37 are fragments, by name. This morning none of them was checked.

**Decisions.**
- *A missing import is shown, not hidden.* A hidden context is for declarations a page makes elsewhere. An import the reader must type belongs in the example.
- *An example that needs a file the repository does not hold is a fragment.* Checking the local-models examples means small model files in the repository or a way to declare a stand-in; that is separate work and is filed.

**Proof.** `book_snippets_compile` passes with every page in its list, and `python scripts/launch_check.py` reports the gate as ok. Each context and each rewritten example was first checked with `corvid check`.

**Not tested here.** The examples are compiled, not run. The 37 fragments are unchecked. The full workspace suite was not run locally.
