### The board has one composer

**Why.** The owner, looking at the board's three boxes (Title, Goal, Request) on 2026-12-14: this should be typed into one composer, and the AI works out what is meant. Sorting a sentence into the right box is the model's work, and the starter is the first thing a visitor sees.

**What this change does.**
- The board starter has one composer. A model is given the message and the selected card and answers a typed `Step`: `Plan(goal)`, `Add(title)`, `Move(to)` or `Say(text)`. The application carries the step out through `plan_goal`, `add_card` and `move_card`, the actions that were already there.
- The three actions stay declared and served; only their forms left the page.
- The starter ships four recorded answers, so a plan, an added card and a move work with no key.
- The board tests, the browser check, the older recorder, the Prompts chapter and the example's README follow.
- Proposal: `docs/proposals/the-board-has-one-composer.md`.

**Decisions.** In the proposal. The one with a cost: with no key, only the recorded sentences do anything, where before any title could be typed into Add card. Accepted and stated in the proposal and the README; the action is one `form_for` away.

**Found while doing this.** I wrote `cards.len()`; a list's count is `length()`, and the error did not suggest it. To be filed: a method that does not exist names the nearest one that does.

**Tested.** The five board tests, which now hold a planned goal, an added card, a move, a move with nothing selected, an unrecorded message and a viewer through the composer. `verify_project_board.py` (keyboard, drag, assistant, restart) and the older recorder against the new page, in headless Chromium. By hand in a browser: plan, select and move, add, and an unrecorded message.

**Not tested.** A live model: no key on this machine, so the prompt's wording has been answered only by the recorded answers. This needs a run with a real model before the launch. Other browsers.
