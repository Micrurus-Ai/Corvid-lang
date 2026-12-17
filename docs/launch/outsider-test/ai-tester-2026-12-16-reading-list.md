# A second AI tester builds an application of its own, 2026-12-16

**What this is.** The same exercise as [the first of the day](ai-tester-2026-12-16-own-app.md): an AI coding agent that had never seen Corvid built a small application of its own choosing from the public README and documentation, with no key, no source code and no help. It does not count toward the gate of five people.

**What it tested.** Corvid 0.2.4 (7ffca05, 2026-12-15), installed by the README's command on Ubuntu 24.04, x86_64, in an empty home directory with no API key. One run, about five minutes of machine time. No browser: pages were checked over HTTP.

**This file is a summary.** The tester's full report, with its program in full, was given to the owner.

## What it built

A reading list: a page of things to read with a form to add one, a model that says why each is worth the time, and a "Remove" button that waits for a second person's approval. 131 lines. `corvid check` accepted the first attempt.

## Result

| Part | Result |
|---|---|
| 1. A page with a list and a form | Works, over HTTP |
| 2. Input that is checked | Works: a range and a rule of its own (`web_address`) both refuse by name. Rough edges are 166 to 168 |
| 3. Storage that survives a restart | Works |
| 4. One step by a model, with no key | Reduced: a recorded title gets its answer; any other gets nothing |
| 5. An action not everyone may do | Works, with approval: signed out is refused, a reader's request waits, a reader cannot approve, a curator approves and the row goes, and nobody approves their own request |
| 6. One test | Works: four pass. Limits are 157, 169 and 170 |

The README's first steps all did what it says, with the two exceptions below. Its 28-line service, pasted and run as written with no key, answered both requests byte for byte as the README shows; that was fixed the same day (149).

## What it liked

- The first check passed; the language reads as it looks, and the board's source was enough to learn from.
- `form_for` and `button_for` gave working forms with the right limits and no HTML written by hand.
- "Approval is the best part. One `approve` line and one `@approval(...)` line gave a queue, a reviewer page, a 202 receipt, a poll address, role checks and a self-approval refusal."
- The checker's messages for a missing `@approval`, an undeclared role, a wrong argument count and a missing match arm each gave the line to paste.
- The message for a missing answer prints the line to add, and it is used without a restart.
- `corvid act` held the same validation and sign-in rule as the web.

## What got in the way

Each is filed on the [market-readiness list](../market-readiness.md) with the number given.

**Tests write to the real database (157, filed that morning).** This tester did write such tests, and found their rows in the application's data afterwards. It removed them with another tool. It named this as a place a careful person would stop.

**"250 lines" (158's neighbour, fixed with this record).** The README says the board's file is 250 lines; the file `corvid new board` writes has 300. The 250 counts lines that are not blank or comments, and the README did not say so.

**Two shapes for a refused form, a position in the message, and one field at a time (166, 167, 168).** A range rule answers `invalid_body` with `path`, `expected`, `found`; a rule of one's own answers `invalid_input` with `field`, `message`, `rule`, names the field `NewItem.link` where the other says `minutes`, and starts its detail with `[0..0]`. With three bad fields, only the first is named.

**A denied approval cannot be tested (169).** `approvals: deny all` makes the test fail in setup, and nothing asserts on the refused path.

**No statement after the first `assert` (170).** The message says so and what to do; the testing chapter does not mention it.

**The migration file holds the machine's path (171).** Its first line names the full path of the source on the tester's machine, in a file meant to be committed.

**A message cut short (172).** Leaving `requires` off an action gives a headline that ends ``found ` `` with nothing after it. The label under it is whole.

**The server will not start without a provider, for a program whose pages are public (155, already filed).**

**After a restart, a held request from a development sign-in cannot be approved (173).** The answer is `requester_lost_access`, because development sign-ins are kept in memory. It matches the documentation, and means approvals that survive a restart cannot be tried on one's own computer.

**The browser chapter and where rules are listed (101, already filed; 174).** Forms start at line 560. The rules a field can carry are in the types chapter and not in the function reference.

**Pages after a refused button (151, already filed)**, **a text box with `pattern` (fixed, #688)**, and small things (175).

## Where it said a person would give up

1. **The AI step.** Someone who wants to see a model answer what they type cannot, with no key.
2. **The browser chapter.** 560 lines before "how do I make a form".
3. **Tests and the database.** Finding test rows in real data, with no documented alternative.

## Not tested

A real browser; a live model; real sign-in; approval after a restart with a real user; a native build, deploy, typed clients, replay and budgets; macOS and Windows; two people editing one row.
