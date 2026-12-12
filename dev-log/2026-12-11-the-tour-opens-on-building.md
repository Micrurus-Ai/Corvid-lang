### The tour and the feature catalog open on building an application

**Why.** Market readiness item 106, by the owner's direction of 2026-12-11: Corvid is not shown through approval. The first `corvid tour` topic was the approval gate, and the feature catalog's table opened on a block of safety rows. The playground shows the tour's topics in the same order, so it would have opened there too.

**What changed.** Order only; no topic or entry was added, removed or reworded.
- The tour's first four topics are the application surface, typed tables, one action for people and assistants, and calcs. The approval topic is fifth.
- The feature catalog's "at a glance" table lists the application rows first.

**Tested.** A new test holds the opening four topics, that none of them is in the safety category, and that the approval topic is still in the tour; another holds that no two topics share a name. The tour's play test, the browser checker's tests, the docs drift test and the docs examples pass. `corvid tour --list` prints the new order.

**Not changed.** `docs/reference/inventions-tour.md` still numbers "compile-time approvals" first among six headline inventions; that page is rewritten, not reordered, and stays open under item 106.
