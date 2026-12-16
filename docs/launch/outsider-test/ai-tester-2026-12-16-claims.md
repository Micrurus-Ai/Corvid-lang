# A fifth AI tester builds an application of its own, 2026-12-16

**What this is.** The last of five the same day ([first](ai-tester-2026-12-16-own-app.md), [second](ai-tester-2026-12-16-reading-list.md), [third](ai-tester-2026-12-16-lending-shelf.md), [fourth](ai-tester-2026-12-16-office-shelf.md)): an AI coding agent that had never seen Corvid built a small application of its own choosing from the public README and documentation, with no key, no source code and no help. It does not count toward the gate of five people.

**What it tested.** Corvid 0.2.4 (7ffca05, 2026-12-15), installed by the README's command on Ubuntu 24.04, x86_64, in an empty home directory with no API key. One run, a few minutes of machine time. No browser. It also made mistakes on purpose to read the checker's messages, and changed its approval policy to see what the checker holds.

**This file is a summary.** The tester's full report, with its program in full, was given to the owner.

## What it built

"Claims": a team's expense claims, with a form to file one, a model that puts each in a category, and a payout that a second person must approve. 110 lines. `corvid check` accepted the first attempt.

## Result

| Part | Result |
|---|---|
| 1. A page with a list and a form | Works, over HTTP |
| 2. Input that is checked | Works, with the gaps the others found (166, 167, 168) |
| 3. Storage that survives a restart | Works |
| 4. One step by a model, with no key | Reduced: an exact-text lookup; nothing typed freely is categorised |
| 5. An action not everyone may do | Works: a member asks, a member cannot approve, a manager approves, nobody approves their own |
| 6. One test | Works: four pass |

Every command and both replies of the README matched, except the sign-in step before the board (158, fixed the same day).

The tester's own caveat: it was never stuck for more than one attempt "largely because `corvid new board` hands you a 250-line program that already contains an identity block, actions, a form, a button and a prompt, and I copied its shapes. A person working from the documentation pages alone would have had a harder time."

## What it liked

- The README's example ran exactly as printed, byte for byte.
- A 110-line program with a table, identity, two actions, an approval policy, a prompt, a page and tests was accepted on the first attempt.
- One `where` rule gave the browser's attribute, the 400 with the field named, and the OpenAPI limits.
- The approval flow worked the first time.
- The server lists every route at start with what it does.
- The recorded-answers reference and the tables chapter are "short, accurate and matched the tool".

## What got in the way

Each is filed on the [market-readiness list](../market-readiness.md) with the number given. What it added to the four before:

**An approval policy that nobody can satisfy compiles (185, fixed the same day).** It named a role that does not grant `approvals.decide`. `corvid check` passed, a request was queued, and nobody could approve it. The book and the checker's own help state the rule the checker did not hold.

**Asking twice queues two approvals, and both run (186).** The same claim was asked for twice, and the manager approved both.

**The line the log says to paste already holds an answer (187).** For a question with no recorded answer whose type is a choice, the line offered carries the first variant. Pasted as it is, a keyboard is recorded as Travel.

**The documentation describes two products (188).** The README says "build the whole app in one language". `docs/README.md` opened with "dangerous AI actions either compile with a proof or do not compile at all" (that paragraph is replaced the same day), and its index mixes pages for users with launch rehearsals, maintainer runbooks and development records.

**An indentation slip (189).** A line indented by two spaces gives "unexpected end of input" at the next line, and then the stale list of declarations (178, fixed the same day). Neither mentions indentation.

**`corvid fmt` rewrites the file with no flag, and the board it is given is not formatted (190).**

**Small (191).** `corvid doctor` reports a Rust toolchain as OK, where the README says none is needed. One error's sentence does not parse (`Claim.insert` on a numbered table). A parameter that is never used gets no warning. A person signed in with no role sees "Forbidden" with a "Back" that leads to the same refusal.

**Also seen again:** the sign-in step in the README (158, fixed); three shapes of refusal, `[0..0]`, and one field at a time (166, 167, 168); the pages after a refused button, and a waiting request shown as a source name and an id (151); no explanation of the `identity` block (164); the browser chapter (101); `corvid test --filter` (179, the line is removed); `corvid run` in a served project (152, fixed); the headline cut short and follow-on errors (172, 177); a missing arm not named (183); sessions lost on restart under development sign-in (173); a choice stored and answered as a tagged object (planned).

## Where it said a person would give up

1. **From the 28-line service to a page with a form, using the documentation alone.** The way is the quickstart, then a 119 KB chapter.
2. **Sign-in.** The `identity` block is explained nowhere it looked.
3. **The step by a model, once a person types something new.**
4. **An indentation slip (189).**

## Not tested

A real browser; a live model; real sign-in and invitations; the board's own assistant; replay, traces, tours, the playground, generated clients, a native build, Postgres; approval expiry and two people saving one row; whether a test can call an action as a signed-in person; macOS and Windows.
