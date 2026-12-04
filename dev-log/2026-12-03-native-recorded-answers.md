# 2026-12-03: A starter's AI step runs as native code from its recorded answers

**What shipped (first run offline F3b, the native half; launch track item 1).**
- **Before:** a project with `[models] answers = "recorded"`, which every `corvid new` starter has, ran on the interpreter only. `--target native` refused it, because a native binary would have asked a provider instead.
- **One wiring for both tiers:** the driver's model wiring moves into the runtime as `providers::with_model_wiring`. Both the interpreter and a native binary now take it: the test stand-in, the project's recorded answers, `CORVID_MODEL`, then every provider. Before, the native binary had its own copy without recorded answers, and that missing piece was the gap.
- **The handoff:** `corvid run --target native` hands the binary the project's answers directory in `CORVID_RECORDED_ANSWERS_DIR`. Only `corvid run` sets it, so a binary run on its own, or shipped, never answers from recorded answers (`corvid ship` already refuses them).
- **Removed:** the `RecordedAnswersNotNative` refusal.
- **Test:** `a_new_projects_ai_step_runs_natively_from_its_recorded_answers`. `corvid new`, then `corvid run --target native` with no provider key, prints the recorded summary decoded natively, and a changed question is refused with the way to record it, as on the interpreter.

**Remains in F3b:** the `--web` starter and the quickstart chapter.
