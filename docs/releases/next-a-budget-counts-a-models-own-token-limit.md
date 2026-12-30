# A budget counts a model's own token limit

This page is the record the next release's notes copy under its own heading, because a budget that was always too small can now stop a program compiling. It is not a release's notes by itself.

## What changed

A model declared with `max_tokens: 200` sends that limit on every call whose prompt sets none. The compile-time `@budget` check now counts it. Before, only a prompt's `with max_tokens` was counted, so such a prompt was called unbounded and its budget got warning `W0252`.

| `max_tokens` on | The request carries | The budget counted before | The budget counts now |
| --- | --- | --- | --- |
| the prompt | the prompt's | the prompt's | the prompt's |
| the model only | the model's | nothing: unknown | the model's |
| both | the prompt's | the prompt's | the prompt's |
| neither | none | nothing: unknown | nothing: unknown, naming the model |

What a request carries has not changed, with one exception below. A prompt that can go to one of several models is counted at the dearest of them, each at its own limit and price. The application contract's `bound_usd` and `unknown_because` follow, in the file a build writes and on both servers.

Two smaller corrections:

- `with repair N` on a prompt that names no model: the interpreter's retry took the default model's own `max_tokens`, `temperature` and `top_p`, which the first request and a built program did not. The retry now carries what the first request did.
- A prompt that says only `output_format:` runs on the cheapest model that gives that format. A served contract priced it at the deployment's default model. Its `bound_usd` is now `null`, with the reason `model_chosen_at_run_time`.

## Who is affected

- A budgeted agent whose prompts leave `max_tokens` to their models, with a budget below the worst case, no longer compiles. Such a budget was always too small for the longest answers its models may give; before, that showed only when a run passed it.
- A client that reads the contract gets a `bound_usd` where it read `null` with `no_max_tokens`.

## What to do

The error gives the worst case. Raise the `@budget`, lower the model's `max_tokens`, or give the prompt a smaller `with max_tokens`.
