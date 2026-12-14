# Project board

Create this project with `corvid new board`. Drag a card onto a column, or press Tab to reach a destination button and Enter to move. The board announces the result and keeps keyboard focus on the card. Other signed-in sessions automatically reread the protected board page. Both gestures and a confirmed assistant move submit the same `MoveCard` input. Its revision identifies the board state the caller saw. If someone has moved the card since, the action returns `Changed(current)`. A missing card returns `Deleted`.

From this directory, initialize the example and serve it. To try it on your own computer with no identity provider, use the development sign-in:

```sh
corvid migrate up
corvid run src/main.cor --target interp
corvid serve --dev-sign-in
```

Open `http://127.0.0.1:8080/auth/dev`, type a name and tick `editor`. The flag works only on this computer and stores no users; see [trying an app locally](https://github.com/Micrurus-Ai/Corvid-lang/blob/main/docs/guides/auth.md#trying-an-app-locally-corvid-serve---dev-sign-in). To serve it for other people, set `CORVID_OAUTH_GOOGLE_CLIENT_ID` and `CORVID_OAUTH_GOOGLE_CLIENT_SECRET`, run `corvid serve src/main.cor`, and invite each person.

The seed command adds two cards. An editor adds and changes work from one place, the composer beside the columns: write what you want and press **Send**. The application gives a model your message and the card you have selected, as typed data, and the model answers with one typed step: `Plan(goal)`, `Add(title)`, `Move(to)` or `Say(text)`. Each step is carried out by the action a button or a program would call (`plan_goal`, `add_card`, `move_card`), so a plan's tasks arrive as typed rows in one transaction, the table numbers each card, and a move is checked like any other. The project answers from `answers/`, which holds a plan for "Launch the newsletter", "Add a card to book the venue", and "Move this one to Done" for the seeded card, so those work with no account or key; anything else says so and changes nothing. To write anything, set a provider's key (such as `ANTHROPIC_API_KEY`) and `answers = "live"` in `corvid.toml`. An invited viewer can read the cards' titles, positions and revisions, and has no composer. **Select** marks a card as yours to talk about: `read_board` gives the page, and an assistant you allow, the cards and the card you have selected as typed data, so "move this one" knows which. The selection is kept per person. The three actions stay declared and served: a program, a generated client or an assistant you allow calls `add_card`, `plan_goal` and `move_card` directly, and you can put a form for any of them back on the page with `form_for`. An assistant outside the application reads `list_cards` or `read_board`, proposes `move_card` or `add_card` and waits for the signed-in editor to confirm. The server checks permission again at confirmation.

Under the columns, **Activity** lists what was done in your name, newest first: your own moves and your assistant's requests. Each entry shows your decision, any reviewer's approval and the result separately. Confirm or decline a waiting request there. Undo a move while nobody has changed the card since; if someone has, the undo is refused and their edit is kept.

For a disposable local trial with real signed-in sessions and no external identity account, run `python scripts/verify_project_board.py --cli PATH_TO_CORVID --channel msedge` from the repository root with Python Playwright installed. The trial also renames the action and permission, generates the TypeScript client and repeats the keyboard, drag and assistant checks on the generated board.
