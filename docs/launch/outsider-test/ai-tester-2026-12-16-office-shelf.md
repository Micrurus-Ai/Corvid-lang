# A fourth AI tester builds an application of its own, 2026-12-16

**What this is.** The same exercise as the [first](ai-tester-2026-12-16-own-app.md), [second](ai-tester-2026-12-16-reading-list.md) and [third](ai-tester-2026-12-16-lending-shelf.md) of the day: an AI coding agent that had never seen Corvid built a small application of its own choosing from the public README and documentation, with no key, no source code and no help. It does not count toward the gate of five people.

**What it tested.** Corvid 0.2.4 (7ffca05, 2026-12-15), installed by the README's command on Ubuntu 24.04, x86_64, in an empty home directory with no API key. One run, about five minutes of machine time. Pages were checked with curl and in headless Chrome. It also made deliberate mistakes to read the checker's messages.

**This file is a summary.** The tester's full report, with its program in full, was given to the owner.

## What it built

An office's lending shelf: a page of things to borrow with a form to add one (name, owner's email, value), a model that sorts each into a kind, a "Remove" button only a keeper may press, and a write-off that waits for a keeper's approval. 110 lines. `corvid check` accepted the first attempt.

## Result

| Part | Result |
|---|---|
| 1. A page with a list and a form | Works, in headless Chrome |
| 2. Input that is checked | Works; the page a person sees when refused is rough (151, 166, 167) |
| 3. Storage that survives a restart | Works |
| 4. One step by a model, with no key | Reduced: only questions recorded in advance are answered |
| 5. An action not everyone may do | Works, both kinds |
| 6. One test | Works |

Every command and both replies of the README matched, the 28-line service included, except the sign-in step before the board (158, fixed the same day).

## What it liked

- The install took ten seconds, and `corvid doctor` is plain.
- The application is one file of 110 lines, accepted the first time.
- The checker gave the whole `@approval` line to add, and said why a permission could never be satisfied.
- Serving before migrating named the commands to run.
- The form took `min`, `max`, `required` and `minlength` from the type.
- Approvals worked the first time, with two refusals it did not write.
- `corvid act add_item --name ...` ran the action from the command line.

## What got in the way

Each is filed on the [market-readiness list](../market-readiness.md) with the number given. What four testers of four met is in the earlier summaries; here is what this one added.

**Three sentences that were not true (fixed the same day).** The testing chapter showed `corvid test --filter`, a flag that does not exist. The browser chapter gave two more spellings of an import that every example writes `"std:ui"`. The authentication guide's table called CSRF protection out of scope, while the server enforces it.

**No way to run one test by name (179).**

**The authentication guide is written for the people who build Corvid (180).** It opens with source paths, phase numbers and names of pieces of work, and links into working notes.

**A changed table that was not migrated (181).** With a column added and no migration, the server starts, the list page answers, and the first add is a `500` whose log names a missing column and not `corvid migrate`. A missing table is caught before the server listens; a missing column is not.

**The page a person sees when a form is refused (151, and 182).** The form is gone, the heading is the action's source name, and the text carries the type's name, the rule's name and a position. The tester called it "the point where someone decides the built-in forms cannot be shown to real users". A field's label cannot be set (`value_eur` reads "Value eur"), and a field with a rule of its own has no `required`.

**The checker on deliberate mistakes (177, and 183).** A renamed field gives the right error and then a second about `<unknown>`. A `match` missing `Some(Other)` is told it lacks `Some(_)`.

**`board` is a word `corvid new` knows and its help does not say (184).**

**Also seen again:** two shapes of refusal and `[0..0]` (166, 167); only the first bad field (168); no sign-in link after a refused button and a refusal that does not name the permission (151); `corvid run` in a served project (152, fixed the same day); the headline cut short (172); the fallback notice in tests (154); the start-up list not marking an action that waits for approval (175).

## Where it said a person would give up

1. **The browser chapter (101).** "The most likely place."
2. **The step by a model with no key**, for anyone who reads "no API key needed" as "works for my users without a key".
3. **The `500` after a change that was not migrated (181).**
4. **The refusal page (151, 182).**

## Not tested

A live or local model; real Google sign-in; a native build; conflicts, `atomic:` and Postgres; a data directory; assistants, replay, traces, evals, tours, generated clients and budgets; a phone's screen, scripting off and a screen reader; Windows and macOS.
