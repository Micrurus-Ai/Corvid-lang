### The composer moves cards by name

**Why.** The owner, on the demo film: it would be more interesting to name three or four cards and have the assistant move two to In progress and two to Done. The board could not do it. The model was shown only the selected card and could answer only "move it".

**What this change does.**
- The composer's prompt is given the board, the same typed `BoardScreen` the page and an outside assistant read: the cards, and the one selected.
- `Move` carries a list: `Move(moves: List<CardMove>)`, each a card's id and where it goes. The application carries out each through `move_card`, as before. "Move this one" still works: the model reads the selected card's id from the board.
- One sentence now moves several cards to different columns: "Start the first issue and the sign-up page. The name and the release plan are done."
- `scripts/write_board_starter_answers.py` writes the starter's recorded answers from real board states, because an answer now belongs to one exact board. The starter ships ten.
- The live check gains a sentence that names three cards for two columns.

**Decisions.**
- *Ids, not titles.* The model copies an id from the board it was shown; a title would have to be matched, and two cards may share one.
- *One `Move`, not one for the selected card and one for named cards.* The selected card is on the board the model reads, so "this one" needs no case of its own.
- *Each move is its own action call.* A card that changed since the model read it is reported by name and the others still move.

**A cost.** With no key, a recorded sentence works only on the exact board it was recorded for. Before, "Move this one to Done" worked whatever else was on the board. The README says so.

**Tested.** The board's tests on the new recorded answers, among them a goal planned, a card added, a move with and without a selection. The older recorder. By hand: the four-card sentence moved two cards to In progress and two to Done, and the reply names each.

**Not tested here.** Live models: the workflow is run from this branch next, and its result is added below.
