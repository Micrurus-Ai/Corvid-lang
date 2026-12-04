# Project board

Create this project with `corvid new board`. Drag a card onto a column, or press Tab to reach a destination button and Enter to move. The board announces the result and keeps keyboard focus on the card. Other signed-in sessions automatically reread the protected board page. Both gestures and a confirmed assistant move submit the same `MoveCard` input. Its revision identifies the board state the caller saw. If someone has moved the card since, the action returns `Changed(current)`. A missing card returns `Deleted`.

From this directory, initialize the example and serve it with a configured invited-user identity provider:

```sh
corvid migrate up --database board.sqlite
corvid run src/main.cor --target interp
corvid serve src/main.cor
```

The seed command adds two cards. An invited viewer can read their titles, positions and revisions. Assign the editor role to enable moving. The assistant reads `list_cards`, proposes `move_card` and waits for the signed-in editor to confirm. The server checks permission again at confirmation.

Under the columns, **Activity** lists what was done in your name, newest first: your own moves and your assistant's requests. Each entry shows your decision, any reviewer's approval and the result separately. Confirm or decline a waiting request there. Undo a move while nobody has changed the card since; if someone has, the undo is refused and their edit is kept.

For a disposable local trial with real signed-in sessions and no external identity account, run `python scripts/verify_project_board.py --cli PATH_TO_CORVID --channel msedge` from the repository root with Python Playwright installed. The trial also renames the action and permission, generates the TypeScript client and repeats the keyboard, drag and assistant checks on the generated board.
