# 2026-12-14: one sentence moves several cards on the starter board

On the board made by `corvid new board`, plan "Launch the newsletter", then write:

```text
Start the first issue and the sign-up page. The name and the release plan are done.
```

Two cards go to In progress and two to Done. The model is shown the board as typed data and answers `Move(moves: List<CardMove>)`, each move a card's id and a column; the application carries out each through `move_card`, the action the cards' buttons use.

"Move this one to Done" still works with a card selected: the selected card is part of the board the model reads.

With no key, a recorded sentence works on the board it was recorded for. `scripts/write_board_starter_answers.py` writes those answers; run it if you change the prompt or the seed.
