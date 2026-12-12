### The tour's index page opens on building an application

**Why.** Market readiness item 106: what still led with approval. The tour and the playground already open on a small application. The tour's index page (`docs/reference/inventions-tour.md`) still opened on "Compile-time approvals" as invention number one, which is the impression the launch plan says not to give: Corvid is for building an application, and approval is one of the guarantees that make handing its actions to an assistant safe.

**What changed.**
- *The page opens on building*: a small application, define once, typed tables, one action for people and assistants, and calculations the compiler runs. The guarantees follow under their own heading, with approval last.
- *A test holds the page to the tour.* It reads every `corvid tour --topic NAME` on the page and requires that each names a real topic, that the first five are the tour's first five, and that approval comes after building.
- *The readiness list* ticks 106, brings the playground (48), the measure (108) and the choice JSON finding (120) up to date, and files 121.

**Found and fixed.** The new test failed on its first run against the rewritten page: two commands the page has long told readers to run, `corvid tour --topic grounded-provenance` and `corvid tour --topic compile-time-budgets`, name topics that do not exist. The real names are `grounded-values` and `cost-budgets`. A scan of the README, the docs, the site and the CLI found 54 topic names in commands, all real after this fix.

**Filed.** Item 121: an editor colours a clause word wherever it appears, because the list is by spelling. Stronger is the parser reporting which names it read as clause words.

**Decisions.**
- *The page's order follows the tour's order, by test*, so the next reordering of the tour cannot leave the page behind.
- *Approval stays on the page*, last among the guarantees. It is not hidden; it is not the headline.
- *Three tiers.* A documentation change; nothing to offer an assistant.

**Tested.** The catalog's tests pass (six). The new one fails on the page as it was on `main`, and failed on the rewritten page until the two stale names were corrected.

**Not tested.** The page's prose is not checked against each topic's own description beyond my reading of them.
