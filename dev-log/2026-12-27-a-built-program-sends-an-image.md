# A built program sends an image to a model

**Readiness item 390.** Proposal: `docs/proposals/a-built-program-sends-an-image.md`.

## What changed

- Native prompt calls send each `PromptImage` argument as an image part on the user's message, and write `[image]` in the text where it appears. The image's whole value is still the call's recorded argument, as on the interpreter.
- The compiler passes the image parameters' positions and names with the call (`corvid_prompt_call_typed`'s new last argument), so the runtime never guesses an image from a value's shape, and a bad image is refused in the interpreter's words ("invalid image for photo: …").
- One implementation for both engines: `PromptImage::from_argument` reads and checks an image argument, and `MessageSegments::attach_images` puts the images on the turn's last user message, or a new one. The interpreter's copy of each moved into the runtime.
- A repair retry follows one rule on both engines, `conversation::retry_messages`. A prompt with an image resends its first messages, image included, then a user message with only the retry's own text. Any other prompt's retry is its retry text alone, as before.
- `corvid build` still refuses, by name, an image prompt that streams or uses an ensemble, an adversarial check, progressive stages or functions (filed as 402).

## Found and fixed on the way

- The interpreter's repair retry sent no messages, so an image prompt's retry dropped the picture. The new test failed on it (native kept the image, the interpreter did not) before both moved onto the shared rule. Desktop agreed, since the interpreter is its area.

## Checked with Desktop

- **Replay:** a replay matches a model call by its prompt, model, text, arguments and reply schema (`llm_call_matches`), never its messages. The retry's text is unchanged, so a trace recorded before this still replays. I confirmed this by reading the code; no test replays a trace from before the change.
- **Cost:** the estimate before a call counts text only, so an image was never counted, on a first request or a retry. Filed as 400. The charge after the call uses the provider's usage, which includes the image.

## Tested

- `a_built_program_sends_an_image` passed. One program ran on the interpreter and as a built binary against one fake vision model. Both sent the same messages on the first request and the retry: `[image]` in the text, the picture as an image part, and the retry's own text alone after it. Both answered "one pixel".
- `native_ability_builds_a_prompt_that_takes_an_image_and_refuses_a_streamed_one` passed.
- Library tests passed: `corvid-runtime` 1133, `corvid-driver` 345, `corvid-codegen-cl` 78, `corvid-vm` 349.
- Also passed: `image_prompts` (Ollama and OpenAI-compatible shapes), `a_function_calling_prompt_runs_alike_on_both_engines`, `native_route_recorded_answers`.

## Not tested

- Providers other than the OpenAI-compatible adapter on the native side. Native code builds the same `LlmMessage`s, and each adapter turns them into its provider's request shape.
- A bad image passed to a native prompt, refused in the interpreter's words. The code calls the shared function, but no test builds a broken `PromptImage` by hand.
