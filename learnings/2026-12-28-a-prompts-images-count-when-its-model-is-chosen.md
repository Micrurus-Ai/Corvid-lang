# A prompt's images count when its model is chosen

When a prompt with `requires:` (or a route) picks the cheapest model, each image the prompt sends now counts at the most that model charges for one image. Before, only the text was counted, so a picture could go to the model that is cheapest for words but dearest for pictures.

```
model small:
    provider: openai
    name: "gpt-4o-mini"
    capability: vision
    input_cost_per_million: $0.15
    output_cost_per_million: $0.60

model large:
    provider: openai
    name: "gpt-4o"
    capability: vision
    input_cost_per_million: $2.50
    output_cost_per_million: $10

prompt describe(photo: PromptImage) -> String:
    requires: vision
    "Say what is in {photo}."
```

`describe` now goes to `large`. `gpt-4o-mini` counts one image at up to 48,169 tokens, and `gpt-4o` at 1,445, so `large` is cheaper for the whole request. A prompt that sends only text still goes to `small`. The interpreter and a built program choose alike, and both record the same estimate in the trace's `model_selected` event.

- **What each image counts as.** Corvid counts each image at the provider's published ceiling for that model, not at a count worked out from the image's size. The ceiling is an upper bound, so it never counts too few. The ceilings cover Claude models and OpenAI's models. A model whose provider publishes none (an OpenAI-compatible server, a local model, Gemini so far) counts an image as nothing, as before.
- **A provider that reports no token count.** Such a call is now charged the text's bytes plus each image at its ceiling, not the text alone.
- **A provider that counts more than the ceiling.** If a provider counts more for a request than its text and its images' ceilings allow, Corvid says so on standard error and records `corvid.image_ceiling_passed` in the trace. The call is still charged the provider's own count.

Not yet: the compile-time `@budget` bound still reports an image as unknown. That is the next slice of [the proposal](../docs/proposals/a-prompts-images-count-in-its-cost-estimate.md).
