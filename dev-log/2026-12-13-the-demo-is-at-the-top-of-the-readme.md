### The demo recording is at the top of the README

**Why.** The owner watched the draft recording and said yes to it, and yes to putting it at the top of the README (2026-12-13). Market readiness item 102 is done when the demo is a program in `examples/`, run by a test, with the recording at the top of the README.

**What changed.**
- *`docs/assets/board-demo.gif`*: the demo's three beats, 23 seconds, made by `scripts/record_board_demo.py` from `main` and converted to an animated image, which is what a README on GitHub can show inline.
- *The README shows it* under its first line, with one sentence saying what happens in it and that it was recorded by the script on the starter's recorded model answers.
- *A test* holds that the recording the README shows exists, comes before the first example, and that the README says how it was made.

**Decisions.**
- *An animated image, not a video file.* GitHub shows a video in a README only when it was uploaded through the site; a file in the repository is shown as a link. The image plays where the reader lands.
- *The caption says "recorded model answers".* A reader should not take it for a live model.
- *The image is committed; the script that makes it is the source.* When the board changes, the script is run again and the image replaced.
- *Three tiers.* The front page shows the cross-tier claim: a model's answer becomes rows on the page, an assistant uses the page's own action, one rename is caught everywhere.

**Tested.** The front-page tests pass (seven), and the launch check's pull-request gates pass with the new README.

**Not tested.** How the image looks on GitHub's page, until this is merged. It is 2.9 MB; on a slow connection it loads after the text.
