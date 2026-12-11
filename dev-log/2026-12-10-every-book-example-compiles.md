### The book's browser chapter is held to the test that compiles its examples

**Why.** Part of market readiness item 42 (every README and book example works). A test compiles the `corvid` blocks of the README, the guides and every book chapter with examples, except one: `docs/book/19-browser-views.md`, the longest chapter, with 25 `corvid` blocks. Added to the test, 20 of the 25 failed.

**What the failures were.** None was wrong syntax. They were of three kinds:
- *Browser code the test could not compile.* Eight examples use `component`, `browser callback` or `import "std:ui"`. The test compiled each block as bare text, with no file, so an import had nowhere to resolve from. `corvid check` on the same text passes.
- *Missing the one import.* Three of those eight used `ui.` without the `import "std:ui" as ui` line a reader needs to run them.
- *Fragments labelled as programs.* Twelve are a few lines from inside a larger program: a statement, a route, or a `calc` that uses types declared elsewhere.

**What changed.**
- The test compiles an interpreter example (`corvid interp`) as a saved file, the way `corvid check` compiles what a reader saves, so imports resolve.
- The chapter is in the test. Its five whole programs still compile natively; eight examples are marked `corvid interp` and compile, three of them with their import line added; twelve are marked `corvid-fragment`, which is what they are.
- So 13 of the chapter's examples are now compiled on every change, where none was.

**Decisions.**
- *Label a fragment as a fragment; do not pad it into a program in this slice.* Turning each of the twelve into a whole program means writing the types and routes around it, twelve times, in a chapter whose text refers to those lines. That is worth doing and is filed.
- *Compile as a file, not as text.* It is what the reader's own `corvid check` does. The text-only entry point stays for examples that need nothing else.

**Found while working, to be filed.**
- The chapter has 39 fragments in all (27 were already marked) that no test checks.
- Compiling text with no file reports an import as "qualified type `ui.View` requires cross-file resolution, which is not yet implemented". Imports are implemented; the sentence is stale, and is seen by anyone using the compiler as a library.

**Proof.** `book_snippets_compile`: with the chapter added and nothing else changed, it fails naming 20 blocks; with the labels and the file-based compile, it passes. Every other guarded page still passes.

**Not tested here.** The examples are compiled, not run in a browser. The relabelling was done by a script that asked `corvid check` about each block; the result was read as a diff, block by block.
