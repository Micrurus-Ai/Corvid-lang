### The board's reply leads with the outcome

**Why.** The owner, on the board film, of the reply under the composer: how can this be improved. It was one grey paragraph, "Assistant: Moved "…" to In progress. Moved "…" to In progress. Moved "…" to Done. …", the one part of the board that still read as a log line.

**What this change does.**
- A reply says what was done first, then the particulars: **Moved 4 cards**, then a line for each column they went to ("In progress: Write the first issue, Build the sign-up page"). A plan is **Planned 5 cards** with the goal under it; a card added is **Added 1 card** with its title.
- The "Assistant:" prefix is gone. Where the reply sits says who is speaking.
- A card that could not be moved (it changed, or is gone) is counted on a line of its own, "1 card could not be moved. Ask again.", and is not in the count of cards moved.
- `std:ui` gains `ui.outcome(headline, particulars)`, drawn by Corvid's look: a few words in the page's ink, the particulars quietly under them. It is for any page that says what an action just did.

**Decisions.**
- The light version, agreed with the owner: the reply stays text, with its lines kept apart, and is not stored as structured data with tags and a panel. That would have cost more of the board's one file for something secondary to the cards moving.
- Grouped by where cards went, not listed in the order asked: the reader checks a column at a time, as they read the board.
- One card moved is said the same way ("Moved 1 card", then "Done: Review the changes"), so there is one shape to read.

**The cost.** The board is 248 lines, up from 235; I had said three to five. The grouping and an honest count of what could not be moved are most of it. The comparison page carries the new number, and the film's opening counts the file it films.

**Using all three tiers.** The reply is made on the server from the actions' own results, so it says what happened and not what was asked. The page draws it with one library piece. An assistant calling `ask` gets the same text, first line first.

**Tested.** The board's tests, with the composer's test now holding the new shape for an added card, a moved card, nothing to move and no answer; the look's test; the demo recording and the comparison harness scripted (6 of 6). A rough pass of the film, looked at. The function reference is regenerated.

**Not tested.** A move that fails beside ones that succeed, through a running board (the line is written and not exercised by a test). Dark mode.
