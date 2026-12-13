### The demo recording is made by a script

**Why.** The launch plan's demo is the starter board in three beats, and a recording of it (market readiness item 102). A recording made by hand shows what happened once. Made by a script, it can be remade whenever the board changes, and the script can refuse to produce a recording of something that did not happen.

**What changed.**
- *`scripts/record_board_demo.py`.* It makes the board with `corvid new board`, serves it, and drives it in a headless browser while recording the window: a goal is planned into cards; a card is selected and the assistant is asked, and it moves the card; then the real output of `corvid check` on a copy of the starter with one field renamed. A caption names each beat, and the corner says the model's answers are recorded.
- *It checks each beat against the board.* After planning, the four planned cards must be in Planned. After asking, the card must be in Done. The renamed copy must be refused, naming the field. If a beat did not happen, there is no recording.
- *CI runs it* with the beats held briefly, and keeps the video as the artifact `board-demo`.

**Decisions.**
- *Nothing in the recording is staged.* The third beat's text is the compiler's own output from that run, drawn in a plain page; the first two are the served board.
- *Recorded answers, said on screen.* The starter runs on recorded answers until a key is set; the recording shows what a new user sees. A run with a live model is the owner's call, since it is billed.
- *The video is not committed.* It is an artifact of the script. Where it is shown on the front page, and in what format, is the owner's decision.
- *Three tiers.* The recording is the cross-tier claim shown: a model's typed answer becomes rows on the page, an assistant uses the page's own action, and one rename is caught in the page and in the assistant's reply.

**Tested.** The script records all three beats against the built CLI and its checks pass. With the card changed to one the assistant has no recorded answer for, it stops with "the assistant did not move `Plan the release` to Done" and writes no recording.

**Not tested.** On a CI runner, until this pull request's run. The video has been looked at by me and sent to the owner as a draft; the owner has not yet said it is the recording to use.
