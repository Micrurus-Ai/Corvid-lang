### A person carries a card, and the film says things as a person would

**Why.** The owner, on the board film: the person moving a card is not complete, and the sentence the film types should be rethought. The person took a card and the scene ended. The sentence quoted titles the model had just invented, which nobody does.

**What this change does.**
- After taking a card, the person drags it to In progress. The drag is a real one on the page, checked against the board; the film shows the card lifted, carried by the pointer and set down.
- A live film's second message is "The release plan's done. I've picked up the next two, and the one after that is finished too." One card loosely by name and three by where they stand, reading down the Planned column. It needs no titles, so it works whatever the model called its cards.
- The hand-started live check asks the same sentence after its plan and holds where the four cards went.
- The README's recording is made from this film.

**Decisions.**
- By place, not by quoted title, and not notes pasted from a meeting: the first is fully live and cannot break on what the model named a card; the second needed a hidden helper or recorded answers.
- "The next two", not "the first two": the seeded card heads the Planned column, so the sentence reads down it in order.
- A film on recorded answers keeps its own sentence, which names the starter's cards in plain words.

**Tested.** The live check on GitHub held 10 of 10 with Claude Sonnet 5.5, the new sentence among them: the release plan and the third planned card went to Done and the first two to In progress. The live film held every scene, the drag included. The film check as CI runs it passes locally.

**Not tested.** The sentence with another model. One run is one reading of it by this model; the film and the live check fail loudly if a later run reads it otherwise.
