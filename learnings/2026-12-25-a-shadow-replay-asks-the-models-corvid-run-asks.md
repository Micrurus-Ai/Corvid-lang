# A shadow replay asks the models `corvid run` asks

The shadow daemon now answers model calls in its replays the way `corvid run` and `corvid replay` do: from the project's `answers/` folder when `corvid.toml` says `answers = "recorded"`, otherwise from the providers whose keys are set. This holds for both of its tiers, `interpreter` and `native`.

Before, the daemon's interpreter tier always answered from the test stand-in, so a differential shadow replay against a real model never reached that model.

The test stand-in now answers only when the daemon is started with `CORVID_TEST_MOCK_LLM=1`, as for `corvid run`.

A project whose `answers` line names no source Corvid knows stops the daemon at start, with the line and what to write instead.
