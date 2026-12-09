### A test file mocks a tool or prompt it imported (market readiness, item 10)

**The bug.** `mock lookup(...)` in `main.cor`, for a tool imported from `ai.cor` with `use`, failed: "cannot call a value of type `mock target lookup`". A mock could name only a tool or prompt of its own file, so a test could not replace anything its program imported, which is most of what a test of a real project needs to replace.

**Fix.** `check_mock` (`crates/corvid-types/src/checker/decl_eval.rs`) accepts a target imported with `use`: it finds the declaration in the module that owns it, holds the mock to that signature with the types read in that module, and records which declaration the mock stands in for. Lowering gives the mock the id the merged program gave that declaration, so the interpreter's existing dispatch finds it. Nothing in the interpreter changed.

Because the mock replaces the declaration and not a name, a call made inside the imported module meets it too: `describe(id)` in `ai.cor`, which calls its own `lookup` and `summarize`, runs on the test file's mocks.

**Decision: a mock belongs to the file that declares it.** A `mock` in `ai.cor` does not apply to a test in `main.cor`, and that stays. A test's replacements are read in the test's own file; a mock that reached across files would change another file's tests without appearing in them. The report listed this as a second symptom; the first fix is what makes it unnecessary.

**Proof.** `crates/corvid-cli/tests/mock_imported.rs`: an imported tool and prompt mocked, called from the test and from inside the module; a mock with the wrong parameter type refused by the tool's signature; an imported agent still not a mock target. Both tests fail without the fix. Checker and IR suites (658).

**Not done, filed.** A module imported whole (`import "./ai" as ai`) has no way to name a mock target yet: `mock ai.lookup(...)` needs a grammar change. The refusal for a target that cannot be mocked still reads "cannot call a value of type `mock target ...`", which says nothing useful; it should say what a mock can replace.
