### No message names an internal task

**Why.** A native build of a program that uses `replay` was told the feature "lands in Phase 21 slice 21-inv-E-4". A table on another engine was told Postgres is "on the roadmap (B09 P4 and P5)". These are the project's own names for pieces of work; a user learns nothing from them. The second AI tester saw one, it was corrected, and the readiness list (item 99) said others remained. It is on the launch milestone because the launch plan's floor is that what a visitor reaches is honest and readable (#621).

**What this change does.**
- **Sixteen messages reworded** to say what is not built and what to do: native refusals for `replay`, a database handle, a table search and a table conflict; `--with-tools-lib` on a WebAssembly build; `corvid trace-diff --stack` with signing or a format other than JSON; a signed library with `@grounded_pure`; a host calling an agent it cannot; a database engine other than SQLite; a declared function this runtime has not built; and the startup refusal `E5204`, which ended "(arrives in slice 52f)".
- **The error reference** (`docs/reference/errors.md`) is generated from the doc comments of the diagnostic kinds, and about fifty of those carried a task name ("(slice 45k)", "B09 P2 —", "(B51)"). They are removed from the comments, the page is regenerated, and a test refuses one in any meaning.
- **A generated C header** no longer opens with "Phase 22 slices 22-A/22-C".
- **A test reads every crate's source** and fails on a string outside tests and comments that carries a phase number, a slice number, or a task code of the forms that were shown. On its first run it found one more than my search had: a note in a function nothing called, which is deleted.

**Decisions.**
- The test reads strings in the source, not printed output. A refusal for something not built is reached only by a program that uses it; one test per refusal would not catch the next one written.
- `ClosureGap.provided_by` is removed. It held the task code that the startup refusal printed, and nothing else read it.
- Two places are named in the test as not messages and left: each tour's `roadmap` field, which `corvid tour` does not print, and the guarantee registry, which records the piece of work a guarantee came from and prints it in `corvid contract list`. The registry is the larger job (its text also generates the core semantics reference) and stays on item 99.

**Using all three tiers.** The reworded refusals are mostly the ones that tell a developer which tier runs their program: "tables run on the interpreter until they compile natively; `corvid run` picks the interpreter for them" is the sentence that answers "can my whole application be one native program?" in the place they meet it.

**Tested.** The new test (it fails on the old wording: it was written against a list of the strings that were shown); the error reference's drift test after regenerating; the workspace compiles with no warnings; the unit tests of the crates whose messages changed.

**Not tested.** Each reworded refusal by a program that reaches it: the wording changed, not when it is raised.
