### Long text gets a box that grows

**Why.** The owner, looking at the demo film: the composer should expand so the viewer can read the entire prompt. A form drew every `String` field as a one-line box, so a sentence scrolled sideways out of sight. The film had worked around it with a caption; the fault was in the form.

**What this change does.**
- `form_for` draws a text field whose `len_between` allows more than 100 characters as a box that grows with its text: one line when empty, every line in view after that.
- The page's look sizes the box to its text (`field-sizing: content`), with three lines and a drag handle where a browser cannot.
- The page script sends on Enter and starts a new line on Shift+Enter.
- One such box and its button are drawn as a composer: the button is inside the box at its end, a small square with an arrow, faint until there is something to send. The owner asked for this after seeing the first form, a button joined to the side.
- Proposal: `docs/proposals/long-text-gets-a-box-that-grows.md`.

**Decisions.** In the proposal. The rule reads the field's own length limit instead of asking the author for a new word, and one-line things (a title of 80) stay one line.

**Tested.** In headless Chromium on the starter board: the composer is one line (39 px) empty and three lines (81 px) holding an 83-character sentence, nothing scrolls inside it, and Enter sends. The form tests of the interpreter and driver, and every CLI test file that touches forms, actions, the board or the look.

**Not tested.** Firefox and Safari, where `field-sizing` may be missing and the three-line fallback applies: not run. The board's browser check script was not re-run. Shift+Enter and an input method's composing Enter were not exercised by a test.

**Later the same day: focus is shown in grey, not blue.** The owner, on the film: turn the blue to black or grey. The ring around a focused field was the link colour at low strength, and read as a blue box around the composer. A focused field now has a grey ring, and a control reached by keyboard an ink outline. The accent is left for links only. Not tested: the contrast of the grey ring against the page was not measured; the keyboard outline is ink, which is the strongest the page has.
