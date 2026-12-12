### The measure of actions against screenshots runs, with a script in the model's place

**Why.** The launch will compare an assistant using the board's declared actions with one using screenshots, measured, not asserted (market readiness item 108). Running it calls a billed model, which waits for the owner. Everything around the model does not: serving the board, listing and calling its tools, driving a browser, checking the result, keeping every run, writing the report. That is built and tested first, so the first billed call is spent on the measurement and not on finding a broken harness.

**What changed.**
- *`scripts/measure_actions_against_screenshots.py --scripted`.* For each of three tasks and each arm it makes a new board with `corvid new board`, plans the starter's goal into cards from its recorded answer, signs in on the local sign-in page, runs the arm, then reads the cards back and checks them exactly.
- *The actions arm* lists the board's tools at `/mcp` inside the person's session and calls them. `move_card` is offered with `confirm`, so each move waits; the harness confirms as the person and counts it.
- *The screenshot arm* opens the page in a headless browser and carries out clicks and scrolls, giving back a picture after each.
- *A script stands in for the model* in both arms. The report is headed "Scripted run: not a measurement".
- *Running without `--scripted` is refused*, naming what it waits for.
- *CI* runs the unit tests and the scripted run on every pull request.

**Decisions.**
- *The board as shipped.* The starter board declares no `delegation`, so no grant can be made for an assistant outside the session. The measure uses the session, which is what the board offers, and does not add a line to the board to suit itself. The proposal first said "grant" and was corrected.
- *A run is judged by the whole board.* A card moved that nobody asked for fails the run, as does one left behind.
- *A run that breaks is a failed run and is kept*, with what broke.
- *The scripted clicker reads the page to find a button.* A model gets only the picture. This is said in the code and is why scripted numbers are never published.
- *Three tiers.* The harness uses only what a served board gives each tier: the page a person sees, the action behind its button, and the same action as an assistant's tool.

**Found.** An assistant must send a choice as an object naming its variant (`{"variant": "Done"}`); `"Done"` is refused with `expected Column, found a string`. The tool's input schema does say so, so a model that reads the schema can comply, but it is the request side of market readiness item 120 and will cost an assistant a failed call when it guesses. Left as it is here; the measure will show whether it matters.

**Tested.** The scripted run finishes all three tasks in both arms against a real served board (six runs), with one confirmation per move in the actions arm. Before the choice was sent in the schema's shape the three action runs failed and were reported as failed, which is the harness doing its job. Ten unit tests hold the judging, the step limit, the report's label and the refusal to run with a model.

**Not tested.** No model has been called; nothing here is a measurement. The step limits (12, 12 and 40) are set but untried against a model. The screenshot arm's interface (click, scroll, look) is the least a screenshot agent needs; a provider's computer-use tool may ask for more, which slice 2 will find.
