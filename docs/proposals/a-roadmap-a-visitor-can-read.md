# A roadmap a visitor can read

Asked for by the owner on 2026-12-15: "our roadmap is not professional, can we rewrite it and make it professional and well structured".

## What was wrong

`ROADMAP.md` was 3,952 lines and 830 KB. It was the working record of every phase and task since the project began: checklists, verification notes, task codes (`33Q9`, `B21`, `RT-3`), three different orderings of the remaining work, and estimates from several past plans. Someone who opened it to learn what Corvid will bring next could not find out. The first screen was four checklist items about browser progress events.

It was doing two jobs: telling the world where the language is going, and tracking the work. The second had swallowed the first.

## What the page is now

`ROADMAP.md` is one page, about 150 lines, for anyone:

1. Where Corvid is today: the release, what can be built, the stability promise.
2. Now: the launch, as one table of what is done and what is left.
3. Releases: one theme per release from 0.2 to 1.0, and under each a plain list of what it brings.
4. Decided and not yet placed in a release; after 1.0; what Corvid will not do.
5. How the roadmap is decided, and a table of where the work is tracked underneath.

It has no task codes, no checklists and no dates.

## Where the old content went

Nothing was deleted. The old file is [`docs/roadmap/detailed-record.md`](../roadmap/detailed-record.md), moved with `git mv` so its history follows it, with a note at the top saying what it is. Every open `- [ ]` item is still there. Its links were written from the repository root and were pointed back there.

## Alternatives considered

- **Tidy the old file in place.** Reordering 830 KB does not make it readable, and every session would keep appending to it.
- **Split the old file into one page per phase.** More files, same problem: a visitor still has no page.
- **Delete the history and keep only the new page.** The record holds open items and the reasons for past decisions. Losing them is the opposite of the rule that deferred work is never dropped.
- **Dates on each release.** Corvid's rule is that a release is a gate, not a date; a date on this page would be the one line most likely to become untrue.

## What changes for sessions

AGENTS.md says in several places to record something "on the roadmap". A section there now says where that is: the list the work belongs to (launch plan, market-readiness list, backend and AI roadmap, frontend roadmap, detailed record). `ROADMAP.md` changes only when a release's scope or state changes.

`scripts/run_roadmap.py` read the ordered steps from `ROADMAP.md`; it reads them from the detailed record.

## Keeping it true

The page repeats, in short form, states that the launch plan holds. Two copies can drift. For now the rule is that a change to a release's state changes this page in the same pull request. A check that compares the page's launch table with the launch plan is worth adding and is filed on the market-readiness list.

## Not in scope

Rewriting the backend and AI roadmap or the frontend roadmap, which are working lists and read as such; and removing task codes from the detailed record, which is history.
