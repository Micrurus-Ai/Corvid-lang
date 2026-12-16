# A third AI tester builds an application of its own, 2026-12-16

**What this is.** The same exercise as the [first](ai-tester-2026-12-16-own-app.md) and [second](ai-tester-2026-12-16-reading-list.md) of the day: an AI coding agent that had never seen Corvid built a small application of its own choosing from the public README and documentation, with no key, no source code and no help. It does not count toward the gate of five people.

**What it tested.** Corvid 0.2.4 (7ffca05, 2026-12-15), installed by the README's command on Ubuntu 24.04, x86_64, in an empty home directory with no API key. One run, about five minutes of machine time. No browser: pages were checked over HTTP.

**This file is a summary.** The tester's full report, with its program in full, was given to the owner.

## What it built

"Lending Shelf": an office shelf's loans, with a form to record one, a model that sorts each item into a category, a button only a keeper may press, and a write-off that waits for a second person. About 130 lines. `corvid check` accepted the first attempt.

## Result

| Part | Result |
|---|---|
| 1. A page with a list and a form | Works, over HTTP |
| 2. Input that is checked | Works: `days: 45` is refused by name |
| 3. Storage that survives a restart | Works |
| 4. One step by a model, with no key | Reduced: a recorded item gets its category; any other falls to the program's fallback |
| 5. An action not everyone may do | Works, both kinds: by role (401 signed out, 403 without the role, 200 with it) and by a second person's approval |
| 6. One test | Works: five pass |

Every step of the README did what it says, the 28-line service included, except the sign-in step before the board (158, fixed the same day) and the line count (fixed the same day).

## What it liked

- The first check passed, after reading the generated board and two short chapters.
- `form_for` made a working form with the right limits from the type's rules.
- Removing `@approval` gave an error with the whole policy line to add.
- A renamed table field was reported at every use, with line and column.
- The approval rules (wrong role, one's own request) were held with no code of its own.
- HTML typed into an item's name was escaped on the page.

## What got in the way

Each is filed on the [market-readiness list](../market-readiness.md) with the number given. Most were seen by an earlier tester the same day, which is the finding: three testers out of three met them.

**A test writes to the real database (157).** Its test's "test stapler" row appeared on the live page.

**A public page cannot tell who is viewing (160).** `actor` in a route with no `requires` is "undefined name", with nothing on why. It searched five pages and found no description of `actor` or `Caller` outside the board's example. Two attempts and the longest search of its run.

**An action that returns an error answers 200 (162); only the first bad field is named (168); a form's refusal is a third shape (166); pages after a refused button (151); a headline cut short (172); the browser chapter (101).**

**New from this run.** Signing in on one's own computer goes by way of an address that says Google (176). One wrong name gives a second error elsewhere (177). Writing `def` listed an earlier Corvid's declarations (178, fixed the same day). The README copied into the installation is the release's, and so lacks the two files the repository's README now gives for its first example; that ends with the next release.

## Where it said a person would give up

Nowhere outright. Closest: the public page that cannot tell who is viewing (160), and the size of the browser chapter (101).

## Not tested

A real browser; a real model; real sign-in; approvals across a restart; a native build, deploy, generated clients, replay and evals; macOS and Windows.
