### How to refuse blank text

**Why.** The second AI tester (2026-12-13) stored a ticket whose name was three spaces: `len_between(1, 80)` counts characters, and a space is one. "No page says how to refuse blank text" (market readiness item 131).

**What was found.** It can be refused today, with a rule written as a calc, on everything a route or an action receives. A form posted with a blank value is answered `400` with the author's message. Nothing in the book said so.

**What this change does.**
- The Types chapter gains "Text that is not blank": why three spaces pass a length rule, the calc that refuses them, and how to keep a length bound in the same calc. The example compiles under the book's own test.
- A proposal, `docs/proposals/text-that-is-not-blank.md`, decides the stronger form and is not built: a field's rules joined with `and`, and a built-in `not_blank` every tier can check, a table's column included.
- The readiness list: 131 and 133 are marked half done with what remains; three weaknesses found on 2026-12-14 are filed (a byte position at the start of a refused value's message, the book's uncompiled `server` fragments, a missing method that does not name the one that exists).

**Decision.** *`len_between` keeps its meaning.* Making it refuse blank text needs no new word and is what most authors mean, but a rule named for length would do something else, and a row of spaces already in a table would stop being readable.

**Tested.** By hand against a served program: a blank form value and an empty one are refused with the message, and real text is accepted. The book's snippet test.

**Not tested.** Nothing in the compiler or runtime changed.
