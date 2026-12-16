### "What works today" no longer leads a user into working notes

**Why.** A tester followed the links on "What works today" and landed in the project's working notes (part of readiness item 165).

**What changed.** The sentence about the check that reads the page no longer links to its proposal. The closing section links to the roadmap and the stability page; the two working lists (what is being fixed before launch, and the test behind each README claim) are still linked, in a sentence that says they are written for the people who build Corvid and are not needed to use it.

**Tested.** The links on the page resolve. The page's table, which the release check reads, is unchanged.

**Not tested.** The release check itself was not run locally; CI runs it.

**Still open on item 165.** `/favicon.ico` answers 404, and a person lands on `/` after signing in and not on the page they asked for.
