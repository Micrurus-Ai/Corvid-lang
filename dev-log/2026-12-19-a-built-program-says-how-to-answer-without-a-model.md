# A built program says how to answer without a model

Fixes #1006, found by an AI tester on 0.2.6-beta.1.

The tester called a prompt on a built server with no model set. The request failed with 500, and the log said to set `CORVID_ANSWERS=recorded` or `answers = "recorded"` in corvid.toml. A built server reads neither, so following the message did nothing.

A built program does read recorded answers from `CORVID_RECORDED_ANSWERS_DIR`. Native code reads that variable when its runtime starts, and a built server's route runner inherits the server's environment, so the server needs no change. What was wrong was the message and the reference page:

- The no-model message (`RuntimeError::NoModelConfigured`) now names both ways. Under `corvid run`, `corvid serve` and `corvid test`, set `CORVID_ANSWERS` or edit corvid.toml. A built program or server reads its recorded answers when `CORVID_RECORDED_ANSWERS_DIR` names the directory. The message is written in `corvid-runtime-core`, below the crate that defines the variable's name, so a unit test in `corvid-runtime` holds the two to the same name.
- `docs/reference/recorded-answers.md` has a new section, "A built program or server". It also no longer says a binary run on its own never answers from recordings.

The variable is never set for you. A shipped server answers from recordings only when whoever starts it sets the variable.

Tested:
- `native_route_recorded_answers::a_built_server_answers_from_recorded_answers_when_started_with_their_directory`:
  - `corvid serve` with `answers = "recorded"`, and a built server started with the variable, give the same answer.
  - Started with neither, the built server answers 500, and its log names the variable.
- `the_no_model_message_names_how_a_built_program_reads_recorded_answers`
- `first_run_offline` (8 tests)

Not tested: Windows.
