# An assistant using Corvid's actions, against one using screenshots

Measured on 2026-12-13 with Claude Sonnet 5.5, the same model in both arms. Thirty runs, $1.17 in all. The design is in [the proposal](../../proposals/measure-actions-against-screenshots.md); the table the script wrote is [results.md](results.md); every run is kept beside it, one JSON file each, with each call the model made and what came back.

## What was compared

The same three tasks on the board `corvid new board` makes, five runs of each, done two ways:

- **Actions.** The model is given the tools the board offers at `/mcp` and calls them. The board's `move_card` asks its person to confirm each move; the script confirms and counts it.
- **Screenshots.** The model is given the provider's computer-use tools and a browser window showing the board. It looks at pictures of the page and clicks.

After each run the board's cards are read back and checked exactly: the right cards in the right column, and no other card moved.

## What was found

Both ways finished every run: 15 of 15 each.

| Task | | Actions | Screenshots | Screenshots took |
|---|---|---|---|---|
| Move one named card | tokens in | 5,556 | 18,162 | 3.3 times as many |
| | cost | $0.013 | $0.038 | 2.9 times as much |
| | seconds | 2.3 | 3.1 | 1.3 times as long |
| Move the selected card | tokens in | 5,793 | 18,172 | 3.1 times as many |
| | cost | $0.015 | $0.038 | 2.6 times as much |
| | seconds | 3.1 | 3.6 | 1.1 times as long |
| Move every Planned card (five) | tokens in | 9,844 | 47,562 | 4.8 times as many |
| | cost | $0.029 | $0.102 | 3.5 times as much |
| | seconds | 8.2 | 13.9 | 1.7 times as long |
| | steps | 7.2 | 14.8 | 2.1 times as many |

Each figure is the mean of five runs.

In one sentence: on these tasks both ways got the work done, and through the board's actions the model read about a third to a fifth as much, cost about a third as much, and was somewhat faster, with the gap growing as the task grew.

## What this does and does not show

- **It is one application, one model, three small tasks, five runs each.** A different model, a different screenshot agent, a busier page or a harder task could move these numbers either way. Five runs give a mean, not a distribution.
- **It does not show that screenshots fail.** They did not. The difference here is cost and time, not success.
- **The confirmation is counted, but not a person's time to give it.** Each move through the board's actions waits for its person to confirm. The script confirms at once. A real person would take longer, and the actions arm's seconds would grow by however long that is. A click on the page's own button needs no confirmation.
- **The screenshot arm's time includes waiting for the page to settle** after each click (0.3 seconds of quiet), which any screenshot agent has to do before it can look again.
- **Prompt caching was off**, and every token was counted at the full input price, so the cost can be checked by hand from the token counts. With caching both arms would cost less.
- **Two faults in Corvid were found and fixed before this run**, by the pilot: a tool for an action that takes one record had no object schema, and a tool's definitions were carried where a model's provider does not look. With either fault the actions arm failed. The run above is on the fixed version. That history is in the dev-log for 2026-12-12 and 2026-12-13.

## To run it again

```text
python scripts/measure_actions_against_screenshots.py --cli PATH_TO_CORVID --scripted
python scripts/measure_actions_against_screenshots.py --cli PATH_TO_CORVID --model claude-sonnet-5-5 --limit-usd 25 --out docs/launch/measured --runs 5
```

The first costs nothing and tests the harness. The second calls a paid model; the limit has no default, and the script stops before a call that could pass it. On GitHub, the workflow `measure actions against screenshots` runs the second by hand with the repository's key.
