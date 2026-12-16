### A built program asks the local model too

**Why.** `[models] unrecorded = "ollama:<name>"` names a model on this computer for a question nobody recorded. It ran on the interpreter only (issue #729, the native half of #725). Under the rule that a feature is done when it runs on the interpreter and in native code, it was not done.

**What this change does.** `corvid run` already hands a built program the project's recorded answers, as a directory in `CORVID_RECORDED_ANSWERS_DIR`. It now hands it the model the project names as well, in `CORVID_UNRECORDED_MODEL`, after checking the line as it always did. Both sides make their answers with one function, `RecordedAnswers::for_project(dir, unrecorded)`, so they cannot ask differently. A binary run on its own is unchanged: only `corvid run` sets either variable.

**Tested.** `a_local_model_named_in_the_project_answers_what_nobody_recorded` and `a_hosted_model_named_for_unrecorded_questions_is_refused_before_anything_runs` each run the same project with `--target interp` and `--target native`: the recorded question is answered from the file, only the new one reaches a stand-in that speaks Ollama's protocol (asked exactly once), and a hosted model on the line is refused before anything runs. The first-run tests pass unchanged. 14 tests, on Linux.

**Not tested.** The native arm was not run before the change to watch it fail; before it, nothing handed the binary the model, so the new question had no answer. A real Ollama. macOS and Windows, which CI runs. `corvid serve` with a built server.

**Both tiers.** Runs on the interpreter and in native code, by one test.
