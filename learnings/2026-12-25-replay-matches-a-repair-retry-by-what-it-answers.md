# Replay matches a repair retry by what it answers

A prompt with `with repair N` asks the model again when its reply does not fit the prompt's type. The retry's text holds the prompt, the reply that was refused, and why it was refused.

`corvid replay`, and a built program run with `CORVID_REPLAY_TRACE_PATH`, now match a recorded retry by the prompt's text and the refused reply, not by the words that say why. Those words can change between releases (they did when a broken rule's refusal was reworded), and a trace recorded before such a change still replays.

Every other change still stops the replay with a divergence: a different prompt text, on the first call or a retry, a different refused reply, different arguments, another model.

Recorded answers in `answers/`, and a durable job's record of a call, match a retry the same way; see [recorded answers match a repair retry by what it answers](2026-12-25-recorded-answers-match-a-repair-retry-by-what-it-answers.md).

See the [proposal](../docs/proposals/replay-matches-a-repair-retry-by-what-it-answers.md).
