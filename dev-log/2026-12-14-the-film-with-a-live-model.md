### The film with a live model

**Why.** The owner, on the board film: make the cards calmer, film with a live model so the "answers are recorded" note can go, film at 60 frames a second, and show the comparison earlier.

**What this change does.**
- `scripts/record_board_film.py --live MODEL` films the board asking that model. The plan's cards are then not known in advance, so the film reads the cards the model made, writes a sentence that names two of them to start and one as done beside the seeded card, and checks that each went where the sentence said. The note under the window names the model.
- The film shows the two line counts two seconds in. The full comparison stays at the end.
- The hand-started live check (`try-the-board-with-a-live-model.yml`) gains a `film` box. Ticked, it installs the film's fonts and an encoder, films the board asking the model, and keeps the film as the artifact `board-film`. It makes about four more paid calls and runs only when asked for.
- The recorder waits up to two minutes for the page to answer, in place of twenty seconds, because a live answer takes seconds.

The calmer cards are their own change (a card's controls are shown only when it is pointed at), and 60 frames a second needed no change: `--fps 60`.

**Decisions.**
- With recorded answers the film still says so. Only a film that asked a model says it was filmed with one.
- The film names the model as it was asked for (`claude-sonnet-5-5`), so the line is exactly what was run.
- If the sentence naming the model's cards would not fit the composer, the run fails and is filmed again, in place of cutting a title.

**Tested.** A rough pass and a full pass on recorded answers (49 seconds at 60 frames a second, every beat held). One live film on GitHub with Claude Sonnet 5.5: six cards planned, four moved by name, every beat held; the live check in the same run held 9 of 9.

**Not tested.** A live film with another provider's model; the workflow passes only the Anthropic key.
