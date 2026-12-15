### The board says things plainly

**Why.** The last of the seven limits the owner asked to remove before private testing (market readiness item 142). Two lines on the board read as machine output: a button's announcement was its label and "completed" ("Invite the first fifty readers: Take completed."), and an activity entry ran a field's name into its value ("message Launch the newsletter").

**What this change does.**
- A card's announcement is the card, what was pressed, and that it is done, each a phrase of its own: "Invite the first fifty readers: Take. Done.", "Plan the release: Move to Done. Done."
- An activity entry tells each name from its value and starts with a capital: "Message: Launch the newsletter", "Card: 1, position: 0, to: Planned".
- Both are in the scripts `corvid serve` ships, so every application with card columns or an activity panel gets them, not only the board.

**Looked at and left.** The item also asked about an Undo on an `Ask`, whose effect a person cannot guess. It does have one: undoing an Ask reverses the changes that message made, the cards it moved. With the entry now reading "Message: …" above the button, what it undoes is on the page. Removing the button would have taken away a real ability.

**Using all three tiers.** The announcement is the page's; the activity entry is the person's view of what they and their assistant did through the same actions.

**Tested.** The board's browser check, which runs in CI, now holds both wordings exactly: the announcement after a move by keyboard and by drag, and an entry's inputs while it waits and after it is undone. It passes for both of its actions. The demo recording, the film check and the comparison harness scripted (6 of 6) pass.

**Not tested.** A screen reader's reading of the new announcement.
