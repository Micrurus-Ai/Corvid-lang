### The film fits its window and shows a person

**Why.** The owner asked what I would change in the board film, then said to do all of it, and to drop the line naming the model: no "filmed with" line at all.

**What this change does, in the film.**
- **A plan fits the window.** With a live model the plan was six cards and the seventh card on the board ran off the bottom. The board's window is taller (drawn a little smaller), the plan asks for three to five tasks, and the film fails if more arrive.
- **Nothing is left as an empty third.** The code, the list of files and the compiler's answer are measured once, hidden, then drawn as large as their window allows and centred in it. The size is fixed before the first line arrives, so nothing shifts as lines appear. The list of files grows only a little, so its columns stay aligned.
- **A person uses the board.** After the sentence that moves four cards, the pointer rests on a card nobody owns, its controls appear, **Take** is pressed and the person's initial appears on it. It comes after the last question to the model, so a name on the board changes no recorded answer.
- **The two line counts are held 2.5 seconds**, up from 1.7.
- **No line about a model.** A live film has no note. A film on recorded answers still says its answers are recorded.
- The film hides the board's `move-outcome` status line, which is there for screen readers and read as stray text in a frame ("…: Take completed.").

**What this change does, on the board.**
- The plan asks for three to five tasks, not three to six. Five is a plan a person can read at once.
- The subtitle said "use its move buttons", which are hidden until a card is pointed at. It says "Tell the board what changed, or drag a card to its column."
- The composer had two labels, a section heading and the field's own. It has the field's.

**Found, not fixed here.** "Take completed." is how the board announces a button's action: the button's label and "completed". It reads poorly for any button that is not a move. Filed with the readiness list's item on the board's wording when the list is next ticked.

**Still weak.** After the cards move, the lower part of the board's window is empty, more so now that the window is taller. A camera that closes in on the columns would answer it; not done.

**Tested.** Rough and full passes on recorded answers; the board's five tests; the demo recording, the film check and the comparison harness scripted (6 of 6); the line counts (396 and 235, unchanged). A live film on GitHub with Claude Sonnet 5.5 was made from this branch.

**Not tested.** The board in a browser by hand after the wording change; dark mode.
