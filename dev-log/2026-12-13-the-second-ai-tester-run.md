### The second AI tester run, on 0.2.3

**Why.** The launch plan's gate starts with the AI tester again, on the release that has everything in it. That release is 0.2.3, published today.

**What was done.** A fresh Claude session with no knowledge of Corvid, told not to read this checkout or Corvid's source, was given the outsider brief and an empty home directory. It installed 0.2.3 from the README's command and built the help desk from the public pages.

**What it found.** All six parts work; on 0.2.1 two were reduced. The three places the first run said a person would give up are gone. Its first program, eighty lines, checked clean on the first attempt. It found ten things that still get in the way, filed as market readiness items 124 to 133. The one it said would stop a person: a form to a signed-in route carries no CSRF field, so the post is refused, and nothing says an action's button is the way through (124).

**What changed here.** `docs/launch/outsider-test/ai-tester-2026-12-13.md`, the summary with the two runs side by side; ten items on the readiness list; item 37 brought up to date.

**Decisions.**
- *Filed as reported, to be confirmed as each is taken up.* The tester's findings are its own observations. Item 128 says so in particular: it did not isolate which command writes the trace files.
- *The summary says what the run does not show.* No browser, no live model, and a model that has read the grammar reference is a generous stand-in for a newcomer.

**What went wrong in running it, and was undone.** The tester worked in a scratch directory that held this project's old scripts. A name collision made it run one, which re-applied an old edit to `docs/book/15-testing.md` in the working copy. The tester put this at the top of its report. The change was a duplicate of a section already there; it was undone and nothing was committed. All old scripts were then moved out of that directory. This is the third time in two days an old script of mine has run again; the two notes I keep about it now say to give a tester its own empty directory.

**Tested.** The launch check's pull-request gates pass with the new page and the list.

**Not tested.** None of the ten findings has been reproduced by me yet. Each is reproduced before it is fixed.
