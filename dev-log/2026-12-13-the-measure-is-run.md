### The measure is run: actions against screenshots, thirty runs

**Why.** The owner asked on 2026-12-11 for the comparison to be measured before launch, and on 2026-12-13, having seen the pilot's cost, said to run it in full.

**What was run.** The three tasks, five runs each, both arms, Claude Sonnet 5.5, on GitHub with the repository's key and a 25 dollar limit. It spent $1.17.

**What it found.** Both arms finished all fifteen of their runs. Through the board's actions the model read 3.1 to 4.8 times fewer tokens, cost 2.6 to 3.5 times less, and took 1.1 to 1.7 times less time; the gap grew with the task. The five-move task took 7.2 steps through actions and 14.8 through screenshots.

**What is committed.** `docs/launch/measured/`: the table the script wrote, every run as a JSON file with each call and its result, and a page that says in plain words what was compared, what was found, and what it does not show.

**Decisions.**
- *The page says what the numbers do not show before anyone quotes them.* Screenshots did not fail; the difference is cost and time. The script confirms each move at once where a person would take longer. One model, one application, three small tasks, five runs.
- *The pilot's history is on the page.* Two faults in Corvid made the actions arm fail in the pilot and were fixed before this run. A reader should know the result is of the fixed version, and that the measure is what found them.
- *Raw runs are kept in the repository*, 212 KB, so any figure can be checked.
- *Three tiers.* This is the measurement of the cross-tier claim: the same action is the page's button and the assistant's tool, and the screen's state reaches the assistant as data.

**Tested.** The run itself is the test: each of the thirty runs was judged by reading the board's cards back. The files were searched for session cookies, keys and tokens before committing; none.

**Not tested.** Another model, another screenshot agent, a larger board, harder tasks, prompt caching on. A person's time to confirm. Whether the figures hold on a second day.
