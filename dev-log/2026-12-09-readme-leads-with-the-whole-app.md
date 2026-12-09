### The README leads with building a whole application

**Why.** The owner's direction, 2026-12-09: Corvid is not a safety language, and the README read like one. Its front page spent most of its length on what the compiler refuses. It now leads with what a developer builds: one program for the interface, the backend, the database and the AI.

**What changed.** The README is the owner's text: a 28-line service (a table, a validated input type, a typed prompt, an agent and a route), what it gives you, a one-minute install, eight reasons developers choose Corvid, a comparison with a typical stack, and an honest status. The sections "The problems every team adding AI runs into", "What the compiler checks for you", "Where Corvid is going", the 54-row table and the architecture summary are gone from the front page. Safety is one of the eight reasons ("Safe to hand to AI agents"), which is where the design principle puts it: it is what makes shared actions safe to give an agent.

**Kept, below the owner's text.** How to run the lead example; what the installer does and what a native build needs; a short documentation list; the licence.

**Where the table went.** The 54 rows are now the "At a glance" table at the top of `docs/reference/invention-catalog.md`, with the same links. The shipping contract in `AGENTS.md` and `CONTRIBUTING.md` asked for "a row in the README's invention table"; it now asks for a row in the catalog's table.

**Checked against a running build, and four small corrections to the text.**

- The example compiles, is 28 lines, and the README's own test compiles every `corvid` block.
- Served for real: the first request answers `"Ticket 1 is Urgent"` once the table exists and a model is set, so the README adds the three commands that create the table and start the server, and says a model is needed. Before the migration the same request is a 500.
- The validation error is printed as the server sends it, which has `detail` and `found` beside the three fields the draft showed.
- "If the model answers in the wrong shape, Corvid tells it exactly what was wrong and asks again" is true of a prompt that says `with repair`; the sentence says so.
- The TypeScript client and the SDKs are two commands, so "one command" became "one command each".

**Three tiers.** This is the page that says all three are one program. No behaviour changes.

**Not checked.** That every claim in "Why developers choose Corvid" has a row in the claim inventory (`docs/meta/launch-claim-audit.md`); the audit passes because it reads its own inventory, not the README. Filed: the inventory should carry the README's claims, so the audit holds the front page to its evidence.
