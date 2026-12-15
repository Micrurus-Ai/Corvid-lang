### The front page shows the board's own code

**Why.** The README opens with the recording of the task board, and the first code under it was a different program, a support-ticket service. The owner asked which is better there. A reader who has just watched the board should see the code that made it, and the ticket program shows no button and no assistant, so it could not show the caption's own claim: one action, used by the button and the assistant alike. The owner approved the change on 2026-12-15.

**What this change does.**
- The README shows eighteen lines of the board starter under the recording: the `Card` table, the `move_card` action and the `plan` prompt, with one line on what each gives, and a link to the whole file with its length.
- The launch check holds it (`gate_front_page_excerpt`, on every pull request): each line shown must be a line of `examples/project_board/src/main.cor`, in the file's order, and the length the README gives must be what `benches/comparisons/board_composer/count_lines.py` counts. On its first run it caught my own draft, which showed the prompt above the action; the file has them the other way round.

**Decisions.**
- An excerpt, not the whole file: the board is 250 lines. The excerpt is fenced `corvid-fragment`, which the test that compiles every example skips; what keeps it true is the new gate.
- The service example stays, below the excerpt, introduced as "a smaller program, whole, that you can paste and run". It is the one program on the front page a reader can copy and run with three commands, its requests and replies are run by a test as printed, and "Run the example above" depends on it. Removing it would trade a tested promise for nothing. Whether it should be about something other than tickets is the owner's to say; changing it means new requests, replies and the test's stand-in.
- The length is counted by the script the TypeScript comparison already uses, loaded by the gate, so there is one rule for what a line is.

**Using all three tiers.** The three pieces shown are one per tier on purpose: the table (data and its rules, checked on the form, in the API and on a model's answer), the action (one definition for the button, the endpoint and the assistant), and the prompt (the model call as a typed function).

**Tested.** The launch check's tests, with five new ones for the gate (lines in order pass; a renamed line, lines out of order, a wrong length, and no excerpt each fail and say why); the gate on the real README and starter.

**Not tested.** How the block reads on GitHub's page, which does not colour a `corvid-fragment` block (it does not colour `corvid` either). `readme_example_runs` was not run locally; it reads the first `corvid` block, which is still the service, and CI runs it.
