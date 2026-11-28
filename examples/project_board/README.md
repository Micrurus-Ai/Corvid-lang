# Project board

An editor can move a card with the keyboard or authorize an assistant to move it. Both submit the same `MoveCard` input. Its revision identifies the board state the caller saw. If someone has moved the card since, the action returns `Changed(current)`. A missing card returns `Deleted`.

From this directory, initialize the example and serve it with a configured invited-user identity provider:

```sh
corvid migrate up --database board.sqlite
corvid run src/main.cor --target interp
corvid serve src/main.cor
```

The seed command adds two cards. An invited viewer can read their titles, positions and revisions. Assign the editor role to enable moving. The assistant reads `list_cards`, proposes `move_card` and waits for the signed-in editor to confirm. The server checks permission again at confirmation.

For a disposable local trial with real signed-in sessions and no external identity account, run `python scripts/verify_project_board.py PATH_TO_CORVID --channel msedge` from the repository root with Python Playwright installed. The trial also renames the action and permission, generates the TypeScript client and repeats both interactions.
