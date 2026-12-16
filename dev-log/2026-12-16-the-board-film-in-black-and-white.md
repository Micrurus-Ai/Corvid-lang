### The board's film in black and white, with the line count it has today

**Why.** Two things. The recording at the top of the README said "248 lines in Corvid" while the README says 250, which is what the file is: the file grew after the film was made (issue #744). And the owner chose black and white for everything a visitor sees (the playground, the cover image, the website), and the film was the one thing still on a beige stage with colored code.

**What this change does.** `scripts/record_board_film.py` films on a black stage: captions in white in the same serif, the board in its own dark look, code in white and greys with weight where color was (a keyword is bold, a line taken out is struck through). The film was made again from today's board, so its count is the file's: 250. `docs/assets/board-demo.gif` is the new film at the size and rate of the one it replaces.

The film no longer carries the line "The model's answers are recorded." It is made on the recorded answers a new project runs on, and says what is shown and nothing about how it was made, which is what the owner asked of the demo on 2026-12-14 and 2026-12-15.

**Tested.** The script ran whole, twice (a quick run at 6 frames a second, then the film at 30): each time it reported that all three beats did what their titles say, which it checks as it films. Stills from the film were looked at, sixteen across its length and the card that gives the count, which reads 250. On Linux, Chromium.

**Not tested.** The film with a live model (`--live`), whose path lost only the line that cleared the note. The GIF as GitHub draws it in the README.

**Known and left.** The cards' small labels (Chore, Feature, Research) keep the board's own colors: that is the board's built-in look, not the film's, and making it black and white is its own piece of work.

**Both tiers.** A recording, not something a program does.
