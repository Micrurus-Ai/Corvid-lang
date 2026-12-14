### The board film

**Why.** The owner found the demo recording at the top of the README not good enough to be the first thing a visitor sees: a small, stuttering GIF of a raw browser window. They asked for something in the manner of a product introduction, silent, and over nine drafts on 2026-12-14 said what it should show.

**What this adds.** `scripts/record_board_film.py`, which films the starter board frame by frame:
- the board in a window on a quiet background, a title for each beat, a drawn cursor that types and presses, and a camera that moves in and back;
- a goal written in the composer becomes cards, which arrive one by one;
- one sentence names four cards and they travel to two columns;
- after each, the lines of the starter's own source that did it, with the prompt picked out;
- the same feature's files the usual way, each with its line count, beside the one Corvid file;
- a renamed field and the first place `corvid check` points at, with the count of the rest.

**What is true in it.** Everything shown happened: the window holds the real application in a real browser, the cursor presses the real controls, the code is read from the starter as it is filmed, the compiler's output is real, and both line counts are taken from the files by the comparison's own rule. The run fails if a beat did not do what its title says. Three things are presentation and the script says so: new cards are shown arriving one after another and a moved card is shown travelling, where the page changes at once; and the list of what was done is left out of shot. The model's answers are the starter's recorded ones, and the film says so on screen.

**Decisions.**
- *Drawn one frame at a time.* A screen recording is as smooth as the machine it ran on. Frames drawn and counted give the same film anywhere, at any size and rate.
- *The film found faults in the product, and those were fixed in the product.* The composer that cut off a sentence, the blue focus ring, the ring clipped by the side panel, the send button, a board that could move only the selected card: each became a change to Corvid or the starter, not a patch in the film.

**Not done.** The README still shows the earlier recording; replacing it waits for the owner's word, and for the film to be uploaded where GitHub will play it. CI makes the film small and at four frames a second, so every beat, the code it shows and both counts are held; the film itself is made by hand at full size.

**Tested.** Nine full renders at 1920×1080, 30 frames a second, each checked frame by frame at the moments that changed.

**Not tested.** Other machines: the fonts it asks for (Inter, EB Garamond, JetBrains Mono) were installed on the one it was made on, and it falls back to system fonts without them.
