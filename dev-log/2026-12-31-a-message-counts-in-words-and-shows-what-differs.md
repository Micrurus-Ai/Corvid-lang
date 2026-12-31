# A message counts in words and shows what differs

## What it is

Three findings of the AI testers, all about words.

- **A failed test could show two sides that look the same** (871). Money written for a locale has a no-break space, and a test that expected a plain one failed with `"12,50 €"` on both lines.
- **Messages said `1 error(s) found.`** and `takes 2 argument(s)` (444).
- **`corvid migrate plan` said "existing rows have no value for it" of a table that has none** (869). The plan reads migration files and not the database, so it cannot know.

## Decisions

- **When two sides differ and look the same, each is shown with the characters the eye cannot tell written by their number:** `"12,50\u{a0}€"`. Only then: money would otherwise be hard to read in every failed test. What cannot be seen is the rule a reviewer's page already has, moved beside the function that quotes a text.
- **One function counts, `corvid_ast::counted`,** and `corvid check`, `corvid build` and the rest use it.
- **One message keeps `item(s)`:** the refusal of a `parallel for` that its budget cannot hold. A stopped run records its words, and a replay compares them, so a trace of an earlier release would no longer replay.
- **The migration's sentence says what is true of any table:** "a row stored before it would have no value for it".

## Tested

- `two_sides_that_look_the_same_show_what_differs`: `corvid test` on money with a no-break space prints both sides apart. It was not run on the code before, whose two equal lines the tester reported.
- The library tests of `corvid-ast` (39), `corvid-driver` (383) and `corvid-vm` (353); the runtime's of quoted text, approvals and migrations; the four of the command's test files, the native approval test and the two scripts' tests that read these words.
- Every crate and its tests compile. On Linux.

## Not tested

Two texts that differ only in how an accent is written, `é` as one character or two. They still look the same.
