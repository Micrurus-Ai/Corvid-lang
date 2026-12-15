### What works today

**Why.** The owner asked whether Corvid's limits should be written where a reader finds them, and how other languages that ship with limits do it. They publish one honest line on the front page and a page of their own with a table: Rust's platform tiers, Kotlin's stability levels, Bun's compatibility table. Corvid had the line and no page. Its limits were in error messages, the book and the roadmap, so a developer met one only by running into it.

**What this change does.**
- `docs/reference/what-works-today.md`: seventeen areas, each marked **Works**, **Preview** or **Not yet**, with where it runs (`corvid serve`, a native build, the browser) and the test behind the line.
- The launch check reads the page (`gate_what_works_today`) and fails when a row's test does not exist, when a standing is not one of the three, or when a row goes without a test and is not marked `not built:` with where that was decided. It runs on every pull request, with the front-page claims.
- The README's Status section links to the page, with the owner's word.
- A new test holds one row that had nothing behind it: a native build refuses a program with a form and names `form_for`.

**Decisions.**
- A page with a table, not a list in the README: a README list gets long and goes stale, and the front page already says it shows only what runs.
- Three standings and no more. "Partly" is not one of them; a row that works with a limit says "Works" and states the limit in the same cell.
- A row for something not built names where that was decided in place of a test. Nothing may be marked `rhetoric:` here; a line about what works is a fact or it is not on the page.
- The check reuses the front-page claims' reading of a table and of `path::test_name` evidence; there is one copy of each.

**Found while doing this.** I had told the owner that an interaction Corvid has no piece for cannot be built in it. The book has chapters that draw on a canvas and edit offline in Corvid compiled for the browser; the page marks that area Preview. I corrected it with the owner before writing the page.

**Using all three tiers.** The page is laid out by tier on purpose: its third column is where each area runs, because that is the question a developer brings ("can my whole application be one native program?"), and the starter board is used as the worked answer.

**Tested.** The launch check's own tests, with five new ones for the gate; the gate on the real page (15 rows name tests that exist, 2 marked not built); the form tests with the new native refusal.

**Not tested.** Whether each named test proves its line is a reading, done once here by me; the check cannot do it. I did not run the browser examples behind the Preview row; the row rests on the WebAssembly build test.
