### The board plans a goal into cards (launch spotlight 3)

**Why.** The launch shows a model's answer arriving as typed data and becoming rows on the page. The pieces existed; the program a visitor opens, the board from `corvid new board`, did not use them.

**What changed.**
- The starter has a prompt `plan(goal) -> List<PlannedCard>`, an action `plan_goal` that needs `board.edit`, and a "Plan into cards" form on an editor's page. The cards are added in one `atomic:` block.
- The starter answers from recorded answers and ships one, the plan for "Launch the newsletter"; the form opens holding that goal. `corvid new board` no longer strips the `[models]` table and the `answers/` folder; it keeps the board's own answer and removes the plain starter's.
- A goal with no recorded answer and no key takes `try ... else` and the page says the model could not plan it and how to switch to a live model.

**Decisions.** In the [proposal](../docs/proposals/the-board-plans-a-goal-into-cards.md).
- *The first click works with no key,* by a recorded answer for the goal the form offers. Requiring a key fails the first run; canned cards for every goal would misstate what the program does.
- *Not offered to an assistant.* An assistant is a model and can plan by calling `add_card`.
- *All the cards or none.*

**Three tiers.** Backend: one action holds the permission, the model call, the transaction and the result type. Frontend: the form, its rule and its failure message come from the action. Assistant: plans through `add_card`, the action beside it.

**Tested.** A new test makes the project with `corvid new board` and no provider key: the offered goal becomes four cards on the board; a goal nobody recorded says so and adds nothing; a viewer's post is refused. The starter test now holds that each starter keeps its own recorded answers and no other's. The reference page's example compiles in the docs test.

**Not tested.** A live model: no test calls a provider, so a real model's reply to this prompt, and its titles staying within 80 characters, are unseen. The new test was not re-run against the old starter. The Playwright board script was not run.

**To know.** `corvid ship plan` refuses a project that answers a model call from recorded answers, so the board starter must be switched to a live model before it is deployed. That is the existing rule, now reached by the board.
