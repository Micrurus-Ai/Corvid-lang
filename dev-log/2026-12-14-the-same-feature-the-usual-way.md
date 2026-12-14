### The same feature, the usual way

**Why.** The owner asked whether the demo film should also show what a developer has to write in other languages, and chose TypeScript. A comparison is only worth showing if it is real: written the way a developer who knows that stack would write it, running, and counted by a rule a reader can apply.

**What this change does.**
- `benches/comparisons/board_composer/typescript/` is the board's composer in a usual TypeScript stack: Express, Zod, the OpenAI SDK with a strict schema, Node's SQLite, React. Seven source files.
- It type-checks under `strict`, and its test runs the routes with a stand-in model and holds eleven checks that mirror the Corvid board's own.
- `count_lines.py` counts both sides by one rule: a line that is not blank and not only a comment.
- `benches/comparisons/board_composer.md` gives the numbers, how to reproduce them, what the count leaves out in the usual way's favour, and what a line count does not show.

**Measured.** The composer the usual way: 396 lines in seven files. The whole board in Corvid, with one composer and its final prompt: 192 lines in one file. Until the composer change merges, `count_lines.py` on main counts the board with three boxes, 179 lines.

**Decisions.**
- *The whole Corvid board against only the feature the usual way.* It is the comparison least kind to Corvid that is still simple to state: the TypeScript leaves out sign-in, the history with undo, live updates, drag and drop and the assistant's confirmation, all of which are in Corvid's count.
- *Written fairly.* The model's step is a tagged union with named fields, the natural and shortest shape in TypeScript. Nothing is padded.
- *The duplication is the point, not the count.* The shape of a card, a step and each input is written four times the usual way: a type, a check, a schema for the model, a table. The document says so, and the film's title for the beat is "Written once. Checked everywhere."

**Tested.** `npm run check` and `npm test` in the comparison's folder, on Node 22. `count_lines.py`.

**Not tested.** The TypeScript's page was type-checked and not run in a browser. Its model call was not run against a live model; the test uses a stand-in. Neither is run in CI: the comparison is a measured document, not part of the product.
