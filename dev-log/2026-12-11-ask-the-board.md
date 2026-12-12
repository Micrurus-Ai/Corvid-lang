### Ask the board's assistant (launch spotlight 4, the demo's second beat)

**Why.** The demo's second beat is the model calling the application through the same action as the button. The board had the action and an endpoint for outside assistants, and no way for a person to talk to one.

**What changed.** No new syntax.
- The starter has an **Ask the assistant** box. `ask` reads the person's selected card, asks the prompt `next_step(request, card) -> Step`, and carries out the step.
- `Step` is a `choice`: `Move(to: Column)` or `Say(text: String)`. A move calls `move_card` with the card's revision.
- The reply is kept in a `Reply` row per person and shown on the page. The starter ships a third migration for it.
- The starter ships one recorded answer, for "Move this one to Done" with the seeded card selected, and the box opens holding that request.

**Decisions.** In the [proposal](../docs/proposals/ask-the-board.md).
- *A typed step, not a tool loop.* One model call, and the compiler holds that every kind of step is handled.
- *The model is shown the selected card,* which is what "this one" means and keeps the first-run question independent of the rest of the board.
- *The person's own request runs at once, as them.* An outside assistant still proposes and waits.

**Three tiers.** Backend: `move_card` is the only way a card moves, whoever asks. Frontend: the box is `form_for(ask, ...)` and the reply a line on the page. Assistant: typed state in, a typed step out.

**Tested.** A new test makes the project with no provider key: with nothing selected the reply says to select a card; with the seeded card selected, the offered request moves it to Done and the page shows the reply; asking again, when the card is now different data, says the assistant could not answer and moves nothing; a viewer's post is refused. The other four board tests and the starter tests pass. The prompts chapter's new example compiles in the docs test.

**Not tested.** A live model. How the move appears in the page's activity list, and whether it can be undone there. The Playwright board script.
