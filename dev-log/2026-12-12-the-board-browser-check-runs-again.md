### The board's browser check runs again, and in CI

**Why.** `scripts/verify_project_board.py` drives the board from `corvid new board` in a real browser: a move by keyboard and by dragging, a second tab holding a stale revision, an assistant's move confirmed by its person, a revoked grant, and a restart. The docs name it as the proof of the board's activity history. It ran in no workflow. I had listed it as "not tested" in several reports because this machine had no browser beside the built CLI; with one installed for the measure, I ran it, and it failed.

**What was wrong.** The script had fallen behind the board. When the board gained a "Select" button on every card (so an assistant can be told which card is selected), three of the script's expectations became false: that a viewer's page has no action at all, that a viewer's card has no button, and that the first Tab lands on a card's move button. The board was right and the script was stale, and nothing ran the script to say so. The change that made it stale was mine.

**What changed.**
- *The three expectations say what is true now*: a viewer may select a card and may not move one; a viewer's card has exactly one button, "Select"; the keyboard reaches "Select" first and the move button second.
- *CI runs the script* on every pull request, in the job that already installs a browser for the measure.

**Decisions.**
- *The script is corrected, not loosened.* Each check still pins something: a viewer has no way to move a card, and the keyboard order is the order the controls are written in.
- *A proof named in the docs has to run somewhere.* A script that nothing runs is a claim, not a check.
- *Three tiers.* The script already crosses them: the page, the action behind its button, and the same action called by an assistant under a grant.

**Tested.** The script passes from start to finish in headless Chromium against the built CLI, for the board as shipped and for its renamed variant. Before the corrections it failed at the first of the three.

**Not tested.** It has not yet run on a CI runner; this pull request's own run is the first.
