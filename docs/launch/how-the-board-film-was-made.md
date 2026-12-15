# How the board film was made

The recording at the top of the README is the starter board (`corvid new board`) being used, filmed by a script. This page says what in it is the application and what is the film, and how to make it again.

## What is real

- **The application.** The script makes a new board with `corvid new board`, serves it with `corvid serve`, and drives it in a browser: it types into the composer, presses Send, presses Take and drags a card. Nothing on the board is drawn by the film.
- **The model.** The README's recording was made with `--live`: the board asked a live model for the plan and for what to do with each message. The cards it planned and where it moved them are what that run answered.
- **The checks.** The script fails if a scene did not do what its title says: the goal must become three to five planned cards, each card named in the sentence must end in the column the sentence gave it, the taken card must become the person's, and the dragged card must land in In progress.
- **The code and the counts.** The code shown is read from the starter's source as the film is made, and both line counts are counted at that moment by `benches/comparisons/board_composer/count_lines.py`.
- **The compiler's answer.** The last scene renames a field in a second new board and shows what `corvid check` then prints.

## What the film adds

- The titles above the window, the window's frame, and the pointer.
- The camera's moves toward the composer and back.
- **The motion of a change.** A page changes between two frames, so a viewer would not see a card move. When cards are planned or moved the film shows them arriving and travelling to where the application has already put them.
- The opening and closing cards.

## What the film leaves out

The board's Activity panel and its one-line announcement of a move are hidden, so the scene stays on the cards. They are part of the application and are there when you run it.

## Making it again

With recorded answers, which needs no key and no network:

```console
python scripts/record_board_film.py --cli path/to/corvid --out film
```

Asking a live model, which needs that provider's key in the environment and makes a few paid calls:

```console
python scripts/record_board_film.py --cli path/to/corvid --out film --live claude-sonnet-5-5
```

Both need Python with Playwright and its Chromium, `ffmpeg`, and the fonts Inter, EB Garamond and JetBrains Mono. A film on recorded answers says so under the window. `--frames-only` draws every frame and holds every check without writing a film; CI runs that on each change, so the film cannot drift from the application without a failing check.

The repository's hand-started workflow *try the board with a live model* makes the live film on GitHub when its `film` box is ticked.
