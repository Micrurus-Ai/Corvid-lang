### Real planning cards

**Why.** The owner, on the demo film: make the cards real, like the ones in a real planning tool. A card on the starter board was a title and a row of buttons.

**What this change does.**
- A card carries a label for the kind of work (`Feature`, `Fix`, `Chore`, `Research`), its number, a title, an estimate in points and an owner, and is drawn that way: label and number above the title, estimate and the owner's initials below.
- The model fills them in. The plan returns each task with its label and estimate, and adding a card through the composer carries a whole card. Both are typed, so a label that is not one of the four, or an estimate outside 1 to 13, is refused before it reaches the table.
- A new card belongs to nobody. A card with no owner has a **Take** button, which makes it the person's own (`take_card`).
- `std:ui` gains `tag`, `detail`, `initials` and `avatar`, and Corvid's look draws them. They are for any page, not only the board.
- The starter's migration, its recorded answers (written again by `scripts/write_board_starter_answers.py`) and its tests follow.

**Found while doing this.** My first version gave a card made through the composer to the person who wrote the message. The model is shown the board, so the board now held that person's name, and the starter's recorded answers matched only for the name they were recorded under: a new person's second sentence would have said "could not answer". The board's own test caught it, because it signs in as someone else. New cards are unassigned instead.

**Decisions.** In the amendment to `docs/proposals/the-board-has-one-composer.md`. No due dates or priorities: more than a starter should ask a reader to follow.

**For someone with a board from an earlier version.** The `Card` table has three new columns. A project made with 0.2.3's `corvid new board` keeps its own source and migrations and is unaffected; copying the new source over an old database needs `corvid migrate plan`.

**Tested.** By hand on recorded answers: a goal planned into four labelled cards, four cards moved by one sentence. `corvid migrate plan` on a new board says the migrations match the tables. Seen in headless Chromium. The CLI test files that touch the board, actions and the UI library.

**Also tested.** The board's browser check, unchanged. The comparison harness with a script in the model's place: it failed at first, because its stand-in read a button's place before pointing at the card; it now points first, as an assistant working from the screen must. The add-a-card test now holds the card's label, number and estimate, that an unowned card offers to be taken and an owned one does not, and that taking it makes it the taker's.

**Not tested.** A live model with the richer card: the plan and `Add` now ask the model for a label and an estimate, and only the recorded answers have answered. Dark mode's tag colours were written and not looked at.
