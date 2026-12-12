### The playground and the tour open on a small application, whole

**Why.** With the building topics moved to the front, the first thing the playground showed was a long program of declarations under a paragraph of jargon. A picture of the page made it plain: a visitor learns little from it in the first ten seconds. The owner chose option A for the playground on 2026-12-11, and its opening is the first impression.

**What changed.**
- A new first tour topic, `a-small-application`: a task board in about forty lines, with a table that numbers its rows, a model call whose answer is a typed list, and three routes. Its description says what to try: rename a field, or use an option that does not exist.
- The page shows the whole program: the box is as tall as the program needs, within reason.
- Names written in backticks in a description are shown as code.

**Decisions.**
- *A task board, not the help desk.* The launch demo is the board, and examples are to vary away from tickets.
- *A tour topic, not a playground-only example.* The playground lists the tour's topics from one catalog; a second list would drift.
- *No model call is made.* The program is checked, and its description says so.

**Tested.** The tour's compile and play tests, the browser checker's tests and the agreement test pass with the new topic; a test holds that it is first and stays under a screen in length. The page's Node checks pass (54 examples). Loaded in headless Edge by hand: the page opens on the new example in full and reads "No errors".

**Not tested.** The two edits the description suggests were not typed into the page; the agreement test covers a missing option and a renamed field's kind of error in general, not on this program.
