### The measure's screen waits for a click to land

**Why.** The scripted measure failed on `main` in CI after it merged: in the screenshot arm's task of five moves, two cards were left behind. It had passed here three times in a row. The same fault had shown once before while building, and I had fixed it with a wait of 120 milliseconds followed by a wait for the page's network to be idle. That was not a fix.

**What was wrong.** The board changes its content with a request of its own; it does not load a new page. Waiting for a load state on a page that never reloads returns at once, because that state was reached when the page first loaded. So the only real wait was the 120 milliseconds, which was enough on this machine and not on a CI runner. When it was not enough, the stand-in read where the next button was before the page had moved it, and clicked where the button used to be. A real model would have been exposed to the same thing whenever the board answered slower than the model looked.

**What changed.** The screen watches the page itself. It counts the requests under way (leaving out a stream the page keeps open, which never ends), reads the page's content, and takes a click to have landed only when no request is under way and the content has stopped changing for a short while together. It gives up after ten seconds on a page that never goes quiet.

**Decisions.**
- *Watch what happens, not the clock.* A longer fixed wait would pass until a slower runner came along, and would slow every step of every run for both stand-in and model.
- *A stream is not waited for.* The board's activity history can hold a connection open; counting it would make every click wait the full ten seconds.
- *The settle time is part of the screenshot arm's measured time*, as it should be: a screenshot agent has to wait for a page to change before it can look again. It is 0.3 seconds of quiet per click or key, stated here so the figure can be read with it.

**Tested.** With the board's answer to every action delayed by 0.4 seconds, the five-move task fails with the old wait (two cards left behind, as in CI) and finishes with the new one. The scripted run finishes all six runs three times in a row. Three unit tests hold the wait against a stand-in page: it waits for the request and then for the content to stop changing, it does not wait for an open stream, and it gives up on a page that never goes quiet.

**Not tested.** A CI runner, until this pull request's own run.

**A slip of mine.** The first fix was a guess that passed locally, and I reported the scripted run as passing "three times in a row" as if that showed it was sound. Three passes on one machine say nothing about a race.
