# An AI tester builds an application of its own, 2026-12-16

**What this is.** An AI coding agent that had never seen Corvid was told to build a small application of its own choosing from the public README and documentation, with no key, no source code and no help, and to report what happened. The earlier runs ([first](ai-tester-2026-12-11.md), [second](ai-tester-2026-12-13.md), [third](ai-tester-2026-12-16.md)) followed a brief that names the application; this one chose its own, as the five outside developers will. It does not count toward that gate.

**What it tested.** Corvid 0.2.4 (7ffca05, 2026-12-15), installed by the README's command on Ubuntu 24.04, x86_64, in an empty home directory with no API key. One run, about three minutes of machine time. It had a headless Chrome, so forms and buttons were used in a browser.

**This file is a summary.** The tester's full report, with its program in full, was given to the owner.

## What it built

"Lend-Out": a page listing things lent to friends, with a form to add one, a model that drafts a reminder, and a "Returned" button only a signed-in person may press. About eighty lines. `corvid check` accepted the first attempt.

## Result

| Part | Result |
|---|---|
| 1. A page with a list and a form | Works, in headless Chrome: the form was filled, sent, and the new row appeared |
| 2. Input that is checked | Works: `days: 900` is refused by name, as JSON and as a page |
| 3. Storage that survives a restart | Works |
| 4. One step by a model, with no key | Reduced: the one recorded input gets its answer; every other loan gets the program's fallback |
| 5. An action only a signed-in person may do | Works: 401 signed out, 403 without the CSRF token, 200 with it; the button worked in Chrome |
| 6. One test | Works: five tests pass |

The README's first steps did what the README says, with one exception filed as 158.

## What it liked

- A rule on a field is written once and shows up in the browser form, the JSON error and the compiler.
- A refused value names the field, what was expected and what was found.
- The message for a question with no recorded answer gives the line to paste, and a new answer is picked up without a restart.
- `corvid migrate plan` writes SQL a person can read.
- `--dev-sign-in` made signing in testable in a minute.
- The CSRF refusal says how to send the token.
- The default look needed no CSS.

## What got in the way

Each is filed on the [market-readiness list](../market-readiness.md) with the number given.

**A test writes to the real database (157).** The tester saw that a test of its `lend` action would add a row to the application's own database, and wrote none. Confirmed here on 0.2.4: a test that adds a row, run twice, leaves two rows in the program's database. Filed under wrong results.

**The README's "open the address and the board is there" (158).** A browser is sent to sign in first, and the role `editor` must be ticked. `corvid new` says so; the README does not.

**The browser chapter (101, already filed; 159).** Forms and actions are near line 600 of 1,372 with no heading that names actions; the tester found them with a search. One line says to import `"./std/ui"`, where every example uses `"std:ui"`.

**`actor` on a page anyone may open (160).** The compiler said `actor` is an undefined name and not that the route needs `requires`. The tester found no way for a public page to know whether someone is signed in, and made a second route.

**Testing that a value is refused (161).** A refused value written in a test is a compile error, which the tester liked; the message does not say how to test a refusal as the program runs. It found `from_json` in the function reference on the second attempt.

**No sign-in link after a refused button (151, already filed).** The authentication guide says a posted form with nobody signed in is shown a sign-in link. An action's form shows "authentication required" and "Back".

**An action that returns an error answers 200 (162).** `Err(Deleted)` from an action is answered `200`. The tester expected `404` or `409`.

**"state is in-memory" (163).** For a moment the tester read the start-up line as "my data is not saved". Table rows were saved; sessions and approvals were not.

**The `identity` block (164; see also 155).** No page explains its fields. The tester copied it from the board, with a provider and a role it never used.

**A fallback announced in a passing test (154, already filed), and small things (165).**

## Where it said a person might give up

Nowhere hard. It named two risks: not finding how a form connects to an action (101), and `actor` on a public page (160).

## Not tested

Approval by a second person; a real model; real Google sign-in; a native build; the README's 28-line service and `corvid new --web`; a browser with scripts off; two people editing at once; macOS and Windows.
