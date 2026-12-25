# A shadow replay asks the models `corvid run` asks

This page is the record the next release's notes copy under "what is new" and "what to change". It is not a release's notes by itself.

## What is new

The shadow daemon's replays answer model calls as `corvid run` and `corvid replay` do, on both tiers: from the project's `answers/` folder when `corvid.toml` says `answers = "recorded"`, otherwise from the providers whose keys are set. A differential shadow replay against a named model now reaches that model.

The daemon refuses to start when the project's `answers` line names no source Corvid knows, and says what to write.

## What to change

This changes what the shadow daemon does. Before, its interpreter tier always answered model calls from the test stand-in (`CORVID_TEST_MOCK_LLM_RESPONSE` and its siblings), whatever model a replay named. Now the stand-in answers only when the daemon is started with `CORVID_TEST_MOCK_LLM=1`.

- If you run the daemon against the stand-in on purpose, start it with `CORVID_TEST_MOCK_LLM=1`.
- If you run differential shadow replays against a real model, set that provider's key in the daemon's environment. A differential replay now calls the model, which costs what a call costs.
- In a project that says `answers = "recorded"`, replays answer from the recordings. Start the daemon with `CORVID_ANSWERS=live` to ask live models instead.

## What did not change

Plain shadow replays still answer every model call from the trace they replay.
