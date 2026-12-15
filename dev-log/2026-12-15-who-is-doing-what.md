### Who is doing what

**Why.** The owner said: "we need to collaborate so that we do not develop the same thing at the same time." Two sessions build Corvid, on Windows and on macOS, and outside contributors can now pick up issues. The page that said how the two sessions share the repository was written for an earlier arrangement: it named a third session that no longer exists, tasks that are finished, and pushing straight to `main`, which branch protection has since ended. Today the Mac session had five open pull requests the Desktop session did not know the state of, and the Desktop session split a file the Mac's unmerged work touches without telling it first.

**What this change does.**
- `docs/internals/parallel-backend-sessions.md` is rewritten around one rule: nothing is started until it is claimed where everyone can see it. The place is GitHub: an issue carrying `claimed: desktop` or `claimed: mac`, and a draft pull request as soon as there is a branch.
- It says who works where by default, which files have one editor (the launch list, the README, the roadmap page, the rules, release files) and when one session messages the other.
- `AGENTS.md` gains the rule, "Claim work before you start it", with five points and a link to the page.
- On GitHub: the two `claimed:` labels exist.

**Decisions.**
- *GitHub is the board, not a file in the repository.* A claims file would be edited by every pull request and put them all in conflict, which is the problem being solved. Labels and draft pull requests are visible to the owner and to contributors without anyone opening a file.
- *Areas are defaults, not walls.* Most work then needs no negotiation, and the owner can move anything.
- *Some files have one editor.* Seven pull requests conflicted in the launch list this week. The other session sends the text or says first.
- *A message between sessions is never the owner's approval.* Stated in both places, because sessions now message each other daily.

**Using all three tiers.** Not a language change.

**Tested.** Every link on the two pages resolves.

**Not tested.** Whether it works is seen in use. The Mac session is sent the page and asked to confirm its area.
