### "Try this" in the playground

**Why.** The owner chose option A for the playground on 2026-12-11. I had described it as showing a recorded run beside each example. Building that, I found most examples print nothing: they are the tour's topics, loaded for a reader to try. So the page needed another way to show the checker at work without the visitor knowing what to type.

**What changed.**
- The tour catalog has `SuggestedEdit` (what the change is, the text it replaces, what goes there, and words the checker's answer contains) and a table of them by topic. The opening task board has three: a column that does not exist, text returned where a number is promised, a renamed field other code reads.
- The browser checker's example list carries each example's edits.
- The page shows a button for each and one to put the example back. Pressing one makes the edit and the checker answers.
- A link can open the page on an example with one edit made: `?example=NAME&edit=N`.
- The playground proposal records the correction and what option A is as built.

**Decisions.**
- *Edits live in the tour catalog,* beside the topics they change, so the playground and any later use read one list.
- *An edit is a find and a replace on the program as written,* and a test holds that the text to find occurs exactly once. An edit that no longer applies fails a test instead of silently doing nothing.
- *An unknown link opens the page as usual,* so an old link never breaks.

**Tested.** In Rust: each edit names one place in its topic; each edited program is refused with the words promised. In Node, through the built bindings: each edit made as the page makes it reads as an error containing those words, an edit with nothing to replace changes nothing, and links are read as described. In headless Edge by hand, through the link form: the page showed the three buttons, the edited program, "1 error", and "Line 25, column 32: undefined name `Finished`".

**Not tested.** A press of a button in a browser: the picture was taken through the link form, which runs the same code after loading. No browser runs in CI for the page yet.

**What I got wrong.** I described option A to the owner from the proposal's wording without checking what the tour's examples do when run. The owner was told the same day.
