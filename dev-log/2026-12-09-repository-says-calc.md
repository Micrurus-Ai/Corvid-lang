### The repository's own programs and docs say `calc` and write lambdas without `fn` (pure functions as a headline, Phase 1, slice 4)

**What changed.** Everything a reader or a new project copies from now uses the new spellings:

- every tracked `.cor` file (32 with an old spelling: the standard library, the examples, the corpora, the benchmarks and the test fixtures), converted by running `corvid fmt`, which is the test of the rewriter on real code: 32 converted, none refused;
- the code blocks of the book, the reference and the guides: a block that is a whole program went through `corvid fmt`; a fragment had the same rewrites applied by pattern;
- lambdas and declarations quoted inline in that prose, and the sentences that talked about "`fn`" (now "calc");
- the tour demos, the function reference (regenerated; its script now reads `calc`), and the label `corvid callers` prints for a pure function.

Two `fn` sat inside message strings in `std/rag.cor` (the advice a retired tool prints), where no tool should guess; they were changed by hand.

**Left as they are, on purpose.**

- The grammar reference's "Deprecated spellings" block and the generated error reference, which describe the old forms.
- A Python import's signatures (`fn gcd(...)` under `import python`), until the slice that drops their keyword.
- Proposals, the dev-log and the learnings: they are a record of what was written when.
- Corvid programs written as strings inside Rust test files. They compile with the deprecation warning. They must be converted before the release that removes `fn`, and that is filed.

**Proof.** The compiled book and README snippets, the whole driver suite, the tour's compile and play tests, the checker, syntax and editor suites, the formatter tests, and the function-reference check all run on the converted repository.

**Not checked.** The example apps were not served or opened in a browser after conversion; `corvid fmt` proved each converted file is the same program as before.
