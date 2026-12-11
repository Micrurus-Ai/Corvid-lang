### The board starter can add a card

**Why.** Breadth-test finding 16: the board made by `corvid new board` held only the two cards its seed run wrote, with their numbers in the source. A task board a person cannot add a task to is not one they keep open, and the launch demo's first step (a goal becomes cards) needs a way to add one.

**What changed.**
- `Card` has a key the table numbers, and a title of 1 to 80 characters.
- A new action, `add_card(new: NewCard) -> Card`, needs `board.edit` and puts the card in Planned. An assistant may propose it and waits for the editor to confirm, as with `move_card`.
- An editor's page has an "Add card" form under the columns, drawn from the action's input; a viewer's page does not.
- The seed run adds its two cards the same way, so no number is written in the source.
- The shipped migration creates the self-numbering key.

**Decisions.**
- *One action for the form and the assistant.* The form is `form_for(add_card, "Add card")`; there is no second path that adds a card.
- *New cards go to Planned at position 0.* Choosing a column or a position at creation is the move action's job.

**Three tiers.** Backend: one action with its permission and its field rule. Frontend: the form, its refusal of an empty title and the return to the board come from that action. Assistant: the same action is offered to an editor's assistant, with confirmation, and not to a viewer's.

**Tested.** A new test makes the project with `corvid new board`, signs in as an editor and as a viewer, adds a card through the form (303 back to the board, the card is listed, the table gave it number 3), and holds that an empty title is a 400 and a viewer's post a 403 that adds nothing. With the old starter it fails. The starter, first-run and docs tests (44) pass.

**Not tested.** `scripts/verify_project_board.py` (Playwright) now expects `add_card` among an editor's assistant tools; it was not run. An assistant adding a card through `/mcp` was not exercised in this test.

**To know.** A database made by the earlier starter does not open with the new source: the old table does not number itself, and the runtime refuses it by name rather than guess. A new project is unaffected.
