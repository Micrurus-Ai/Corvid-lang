# Measure an assistant using declared actions against one using screenshots

Status: built and run. The measure was run on 2026-12-13 with Claude Sonnet 5.5 (thirty runs, $1.17) after a pilot of three single runs that found and fixed two faults in how Corvid describes a tool. The results are in [`docs/launch/measured/`](../launch/measured/README.md). [Launch plan](../launch/launch-plan.md), step 5; market readiness item 108. The owner decided on 2026-12-11 that it is measured before launch, with one model for both arms, a small hard spending limit and one pilot run first. The model and the exact limit are confirmed by the owner before the first billed call.

## What is being measured

Corvid's claim is that an assistant uses an application through the same typed actions a person does, and is given the screen as data. The usual alternative is an assistant that looks at pictures of the page and clicks. The launch shows the difference. This measures it: the same tasks, on the same running board, by the same model, once through the board's declared actions and once through screenshots.

For each run it records whether the task was finished, how long it took, how many model calls it made, the tokens in and out, and what that cost. Until it has been run, the launch quotes no figure.

## The two arms

Both arms use the board made by `corvid new board`, served as it is, with the same cards, signed in as the same editor. Neither arm gets a board changed to suit it.

**Declared actions.** The assistant acts inside the person's signed-in session, which is how the board as shipped lets an assistant in: its `identity` block declares no `delegation`, so no grant can be made for an assistant outside the session, and the measure does not add one. The model is given the tools the board lists at `POST /mcp` (`tools/list`), with the descriptions and input types the source declares, and calls them through `tools/call`. `read_board` returns the cards and the selected card as typed data. `move_card` is offered as `assistants: confirm`, so each move waits for the person; the harness confirms it as the person and counts the confirmation, and its time, in the run.

**Screenshots.** The harness opens the board in a headless browser, signed in as the same person. The model is given the provider's computer-use tool: it receives a picture of the page and answers with a click, typing or a request for another picture, which the harness carries out. Nothing about the application is described to it beyond what the instruction says.

The instruction is the same sentence in both arms. Each arm also gets one short paragraph saying what it has: tools, or a browser window. Both texts are in the repository.

## The tasks

Three, from one step to several:

1. **Move one card.** "Move the card 'Write the first issue' to Done."
2. **Act on what is selected.** A card is selected first. "Move the card I have selected to In progress." This needs the screen's state: which card is selected.
3. **Several moves.** "Move every card in Planned to In progress." Five cards: the one the board starts with and the four the starter's goal is planned into.

After each run the harness reads the cards from the database and checks the result exactly: the named cards are in the named column and no other card moved. A run that stops, runs out of steps or leaves the board wrong is a failure, and is counted.

## What keeps it fair

- **One model, one version, both arms**, named in the results with the date.
- **The same step limit** for both arms on each task, set before the pilot and not changed after seeing results.
- **Every run is kept**: the instruction, each model call's tokens and time, each tool call or click, and the final board. The results file is produced from those logs by the same command, so a reader can check any number.
- **Failures are reported** beside successes, for both arms.
- **The confirmation is counted.** The actions arm pays for the person's confirmation of each move. The screenshot arm does not, because a click on the button is the person's own act as far as the board can tell. The results say so, since that difference is part of what is being compared.
- **What it does not show** is written in the results: one application, one model, three tasks, one screenshot agent. A different screenshot agent, a different model or a page built for agents could do better or worse.

## The spending limit

The harness takes the limit as a required argument and refuses to start without one. It keeps a running total from each reply's token counts and the prices in a small table in the repository, and stops before a call that could take the total over the limit, reporting what was finished. There is no default limit and no way to run a billed arm without stating one.

The order of work with a model:

1. **Pilot**: one run of task 1 in each arm. This shows that both arms work at all and what one run costs.
2. The owner sees the pilot's cost and confirms the number of runs.
3. **The measure**: five runs of each task in each arm, if the limit allows; fewer, stated, if not.

## Running it without a model

`--scripted` replaces the model in both arms with a fixed script that makes the right tool calls and the right clicks. It costs nothing and needs no key. It is how the harness itself is tested, in CI: the board is served, the grant is made, the tools are listed and called, the browser is driven, the result is checked and the report is written. It proves the plumbing, and its numbers are labelled as scripted and never published as a measurement.

## One command

```text
python scripts/measure_actions_against_screenshots.py --cli PATH_TO_CORVID --scripted
python scripts/measure_actions_against_screenshots.py --cli PATH_TO_CORVID --model NAME --limit-usd 25 --out docs/launch/measured --pilot
python scripts/measure_actions_against_screenshots.py --cli PATH_TO_CORVID --model NAME --limit-usd 25 --out docs/launch/measured --runs 5
```

The key is read from the environment and never written to a log. Results go to `docs/launch/measured/`: one JSON file per run and a `results.md` with the table, the model, the date, the instruction texts and the list of what it does not show.

## Alternatives considered

- **Quote published figures for screenshot agents.** Cheaper, but they are for other applications and other tasks, and the launch would be comparing its own number with someone else's.
- **Use the board's own "ask" box as the actions arm.** That is the application calling a model with one typed prompt, which is a different thing from an outside assistant finding and calling actions. The outside assistant is the fair counterpart of a screenshot agent.
- **Grant `allow` so the actions arm needs no confirmation.** The board offers `move_card` as `confirm`. Changing the board to make the number better is the thing this measure must not do.
- **A different, stronger model for the screenshot arm.** Then the result would measure the models. One model for both.

## Across the tiers

This is the measurement of the cross-tier claim itself: the backend's action, declared once, is the button on the page and the tool the assistant calls, and the screen's state reaches the assistant as a typed value. The harness uses only what a deployed board serves; it adds nothing to the language.

## Slices

1. The harness with `--scripted` for both arms, the result check, the logs and the report, tested in CI. No model call. *Built 2026-12-12.*
2. The model in both arms, the price table and the limit. Tested with a stand-in for the provider that answers as the script does and reports token counts, so the limit is shown to stop a run. Still no billed call. *Built 2026-12-12. Prompt caching is off and every token is counted at the full input price, so the cost can be checked by hand; the report says so.*
3. The pilot, after the owner confirms the model and the limit.
4. The measure, after the owner sees the pilot's cost. The results are committed; the README and the launch post may then quote them.

## Not in scope

Other applications; other providers; a screenshot agent tuned for this board; speed of the board itself; any claim beyond the three tasks.
