# A contract counts an image in its cost

This page is the record the next release's notes copy under "What a correct program sees". It is not a release's notes by itself.

## What changed

The application contract publishes each action's and prompt's cost as `capabilities.cost`: a `bound_usd`, or `null` with the reasons in `unknown_because`. A prompt that takes a picture (`PromptImage`) always published `null` with the reason `image_input`. It now counts each image at the most tokens one image can take on its model, at that model's input price:

| The prompt's model | `bound_usd` before | `bound_usd` now |
| --- | --- | --- |
| Declared with `provider: anthropic` or `provider: openai` and a `name:` that provider lists, priced, and every other part of the bound known | `null`, `image_input` | the amount, with each image at the model's ceiling |
| Any other model: another provider, or a family the ceilings do not list | `null`, `image_input` | `null`, `image_input`, whose message now names the model and says that stating a model's own ceiling is not built yet |
| A model that bills nothing | `null`, `image_input` | `"0"` for the model's part |

This holds for the contract `corvid build` writes and the one `corvid serve` and a built server publish. A served contract counts each model at its runtime's own ceiling, the same number it estimates a call with.

The `@budget` check works the same way. A budgeted agent whose bound with its images is over its budget no longer compiles. Before, the image made the bound unknown and the check was skipped.

## Why

A budget on a vision agent was never checked before it ran, and a page or an assistant reading the contract could not show what such an action might cost. The ceilings are each provider's published upper bound, so the bound can only over-count.

## Who is affected

- A client that read `bound_usd: null` as "this prompt takes an image" gets a number for a model with a ceiling. Read `unknown_because` for why a bound is unknown.
- A budgeted agent that sends an image to such a model, with a budget below its worst case, no longer compiles. The error gives the bound. Raise the budget, or lower the prompt's `max_tokens`.
