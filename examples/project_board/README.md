# Project board

Create this project with `corvid new board`. Drag a card onto a column, or press Tab to reach a destination button and Enter to move. The board announces the result and keeps keyboard focus on the card. Other signed-in sessions automatically reread the protected board page. Both gestures and a confirmed assistant move submit the same `MoveCard` input. Its revision identifies the board state the caller saw. If someone has moved the card since, the action returns `Changed(current)`. A missing card returns `Deleted`.

From this directory, initialize the example and serve it. To try it on your own computer with no identity provider, use the development sign-in:

```sh
corvid migrate up
corvid run src/main.cor --target interp
corvid serve --dev-sign-in
```

Open `http://127.0.0.1:8080/auth/dev`, type a name and tick `editor`. The flag works only on this computer and stores no users; see [trying an app locally](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/docs/guides/auth.md#trying-an-app-locally-corvid-serve---dev-sign-in). To serve it for other people, set `CORVID_OAUTH_GOOGLE_CLIENT_ID` and `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`, run `corvid serve src/main.cor`, and invite each person.

The seed command adds two cards, and an editor adds more with the form under the columns; the table numbers each one. **Plan into cards** sends a goal to a model and adds the tasks it answers with, as typed rows in one transaction. The project answers from `answers/plan.jsonl`, which holds the plan for "Launch the newsletter", so that goal works with no account or key; to plan any goal, set a provider's key (such as `ANTHROPIC_API_KEY`) and `answers = "live"` in `corvid.toml`. An invited viewer can read their titles, positions and revisions. Assign the editor role to enable moving and adding. **Select** marks a card as yours to talk about: `read_board` gives the page, and an assistant you allow, the cards and the card you have selected as typed data, so an assistant asked to "move this one" knows which. The selection is kept per person. **Ask the assistant** takes a request about the selected card, such as "Move this one to Done": the model is given the card as typed data and answers with a typed step, and a move goes through `move_card`, the action the buttons use. With no key, the project answers that one request for the seeded card "Review the changes" from `answers/next_step.jsonl`. An assistant outside the application reads `list_cards` or `read_board`, proposes `move_card` or `add_card` and waits for the signed-in editor to confirm. The server checks permission again at confirmation.

Under the columns, **Activity** lists what was done in your name, newest first: your own moves and your assistant's requests. Each entry shows your decision, any reviewer's approval and the result separately. Confirm or decline a waiting request there. Undo a move while nobody has changed the card since; if someone has, the undo is refused and their edit is kept.

For a disposable local trial with real signed-in sessions and no external identity account, run `python scripts/verify_project_board.py --cli PATH_TO_CORVID --channel msedge` from the repository root with Python Playwright installed. The trial also renames the action and permission, generates the TypeScript client and repeats the keyboard, drag and assistant checks on the generated board.
