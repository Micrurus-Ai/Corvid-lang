### The board's forms and its activity are calm

**Why.** The owner looked at the board with its new look and pointed at the part under the cards: "this part still looks bad". It did. Three forms sat in one row, each with a solid black button, their values cut off ("Launch the newslette"). Under them the activity list was a numbered list with each entry's detail stacked in four lines and its button floating below.

**What changed.**
- *One field and its button are one control.* A form with a single field is drawn as the field with what it does written at its end, in the field's own colour. Nothing solid. Several on a page no longer compete. A form with more than one field keeps its one solid button.
- *The activity list* (`ui.activity_history`) is one line per thing done: who and what, its inputs under it in small type, when and with what result on one line, and what can still be done about it (Undo, Confirm, Decline) at the end of the line. No numbers.
- *The board* puts its three forms in a section, "Add to the board", one under another, so each has room for what is typed in it.

**Decisions.**
- *The look carries it, not the board.* The fix for the forms and for the activity list is in Corvid's stylesheet, so every application's single-field forms and activity history get it. The board changed one line.
- *Solid is for a form's one decision.* A page with three small forms has no one decision, so none of them is solid.
- *Three tiers.* The interface's look; nothing to offer an assistant.

**Tested.** The board's and the page's tests pass (22), the board's browser script passes (keyboard, drag, confirmation, restart), and the scripted measure finishes in both arms. Looked at in pictures, light and dark.

**Not tested.** Other browsers and a phone. The activity list with a pending confirmation or approval was not looked at in a picture, only an entry that can be undone.
