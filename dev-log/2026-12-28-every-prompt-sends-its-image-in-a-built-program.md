# Every prompt sends its image in a built program

Readiness 402.

**What changed.** `corvid build` refused a prompt with an image parameter (`PromptImage`) when it used an ensemble, progressive stages, an adversarial check or functions. Before lifting the refusal I read each native path: each one builds its messages and attaches the images by `MessageSegments::attach_images`, the rule the plain prompt and the interpreter use, to every member of an ensemble, at every stage, to a function call's request and to the adversarial check's proposer. That refusal went. A streamed answer was different (below).

**Found and fixed on the way.**

- A built ensemble chose its models by the size of the text alone, where the interpreter counts each picture (`PromptSize`). A model whose context could not hold the picture could be chosen in a built program and refused by the interpreter. `EnsembleCall` now carries the image count and the choice is made by `PromptSize::new(estimate_tokens(...), image_count)`.
- The stand-in model's request log (`CORVID_TEST_MOCK_LLM_REQUESTS`) wrote each line in two writes, so an ensemble's members, asked at once, interleaved their lines and the log could not be read. Each request is now one write. The log also writes a message's images (`"images"`), only when it has some, so older tests read the same lines.

**Alternatives.** Keeping the refusal until each path was rewritten: there was nothing to rewrite, so it would have kept a gap that was not there. Sending the image to every stage of an adversarial check: the later stages take text, on the interpreter too, so they carry none.

**Tested (macOS).** `every_kind_of_prompt_sends_its_image_alike` (new; one program with all four, both engines, every request compared, pictures included; it failed before the change, at `corvid build`'s refusal). `native_ability_builds_a_prompt_that_takes_an_image_and_refuses_a_streamed_one` (driver). `a_built_program_sends_an_image` 1, `image_prompts` 1, `an_image_counts_in_a_route_alike_on_both_engines` 1, `native_jobs` 7, `a_job_runs_with_its_projects_settings` 3, `a_long_job_keeps_its_claim` 2, `a_stopped_worker_stops_its_job` 2, corvid-runtime lib 1263, corvid-codegen-cl lib 85.

**Not tested.** Windows and Linux run in CI. A real vision model was not called; the stand-in model checks what is sent.

**Streamed answers (second commit).** The native stream opened with no images, and a weak streamed answer's `escalate_to` sent the stronger model no messages at all. Now:

- `corvid_prompt_stream_open` takes the image parameters and reads them by `prompt_conversation::images_of`, which the whole-answer call now uses too, so there is one reading.
- The escalation sends the conversation, picture included, with what the answer so far adds as one more user message, fitted to the stronger model's window (`MessageSegments::continued`). This is the turn the interpreter builds from the continuation's text. A streamed `escalate_to` with role messages or a history is still refused by name in a built program, as before (the backend roadmap's native-streams widening); this rule is the one it will use.
- The stronger model is chosen counting the picture (`PromptSize`), as on the interpreter.

Alternative considered: `retry_messages`, which keeps the conversation only when it has an image; the interpreter's escalation keeps role messages too, so it would have left that gap.

Tested for the streamed part (macOS): `every_kind_of_prompt_sends_its_image_alike` now streams one answer and escalates another, and compares each request's text as well as its messages; with the escalation's old empty messages put back it fails at the escalated request. `native_ability_builds_every_prompt_that_takes_an_image`, `native_prompt_streams` 29, `native_prompt_json` 25, driver `native_ability` 80, `a_built_program_sends_an_image` 1, `image_prompts` 1, `an_image_counts_in_a_route_alike_on_both_engines` 1, corvid-runtime lib 1263, corvid-codegen-cl lib 85.

Not tested: Windows and Linux (CI runs them).
