# A prompt's images count in its cost estimate

Status: proposed, 2026-12-28. Readiness item 400.

## What is wrong

Before a model call, both engines estimate the prompt's tokens from its text
alone (`corvid_runtime::estimate_tokens`, characters over four). The image a
prompt sends counts for nothing. A `@budget` checks that estimate before the
call, so an image prompt can pass the check and then cost more than the
budget allows. The charge after the call is right, because it uses the
provider's own token count, which includes the image. Since a repair retry
sends the image again (item 390), the gap can be paid twice.

The static `@budget` bound does not have this gap. It reports an image
parameter as unknown (`image_input`), so the checker never claims a bound it
cannot keep.

## The program

```
import "std:io" use PromptImage, io_read_image

model vision:
    provider: anthropic
    name: "claude-sonnet-4-5"
    input_cost_per_million: $3
    output_cost_per_million: $15

prompt describe(photo: PromptImage) -> String:
    route:
        _ -> vision
    with max_tokens 300
    "Say what is in {photo}."

@budget($0.01)
agent caption(path: String) -> String:
    return match io_read_image(path):
        Ok(photo) -> describe(photo)
        Err(_) -> "no picture"
```

Today the check before `describe` counts about 12 prompt tokens. The image can
cost up to 4,784 tokens, which is $0.014 on its own, more than the budget.
After this change the check counts the image at 4,784 tokens. It refuses the
call before anything is sent and says why:

```
error: the call to `describe` could cost $0.0189, over the $0.01 budget
  the estimate counts the image `photo` at 4784 tokens, the most `claude-sonnet-4-5` charges for one image
```

## The rule: count each image at its provider's ceiling

Each provider publishes how it counts an image's tokens. Each rule also has a
largest count one image can reach, because the provider shrinks a large image
to fit. Corvid counts every image at that **ceiling**, not at a count worked
out from the image's size.

- **A ceiling never counts too few.** A budget checked against it cannot be
  overrun by a picture. Counting too many can only refuse a call a little
  early, and the refusal says why.
- **Size formulas do not match what providers bill.** Providers have changed
  their formulas: Anthropic moved from width × height / 750 to 28-pixel
  patches. Developers report bills that differ from the published formula,
  for some OpenAI and Gemini models. A formula that is a few tokens low
  breaks the promise a budget makes.
- **Both engines and the static bound can use the same number.** The static
  bound cannot know an image's size, but it can know its ceiling. The same
  rule then closes the gap at compile time too, with nothing copied.

### Where the ceilings live

One table in `corvid-ast`, next to the model declaration's field names. Both
`corvid-types` (the static bound) and `corvid-runtime` (both engines) already
depend on that crate. The function is
`image_token_ceiling(provider, model_id) -> Option<u64>`.

- Each entry names the provider's page it was read from and the date it was
  read.
- A test asserts that every provider in `PROVIDERS` that bills is covered,
  either by its own entries or by an explicit "no published ceiling".

Each figure below is checked against the provider's page on the day it is
built and recorded with that date:

| Provider | Models | Ceiling per image | Published rule |
| --- | --- | --- | --- |
| Anthropic | every Claude model | 4,784 | 28×28-pixel patches. The visual budget is 1,568 tokens on the standard tier and 4,784 on the high-resolution tier. The higher figure covers both. |
| OpenAI | tile-based models (`gpt-4o`, `gpt-4.1`, the o-series except `o4-mini`) | 1,445 | 85 tokens plus 170 per 512-pixel tile, at most 8 tiles at high detail. |
| OpenAI | `gpt-4o-mini` | 48,169 | 2,833 tokens plus 5,667 per tile. The token count is higher, but the dollar cost matches `gpt-4o`'s. |
| OpenAI | patch-based models (`gpt-4.1-mini`, `gpt-4.1-nano`, `o4-mini`) | at most 1,536 patches × the model's multiplier | 32-pixel patches, capped at 1,536. |
| Gemini | Gemini 3 | 1,120 | `media_resolution` high, the default for images. |
| Ollama | any | none needed | It bills nothing, so an image costs $0. |
| OpenAI-compatible server | any | none published | See below. |

A model is matched by the same family test that `providers.rs` uses to route
it, by the declared `name:`, the id the provider knows the model by.

### When no ceiling is known

This covers an OpenAI-compatible server, a model family the table does not
list, or a Gemini model before 3 whose tile rule has no published ceiling.

- **Under a `@budget`, with a price that is not $0:** the call is refused
  before it is sent. The refusal names the model and the image, and says
  Corvid does not know the most this model charges for one image. It says
  what works today: a model with a known ceiling, or no budget on this call.
  This is the same shape as the refusals `llm_dispatch.rs` already makes
  before a call under a budget, for a model with no price
  (`require_billed_price`) and for a cache write with no price.
- **With no budget open, or at a known $0:** nothing is refused, because no
  check depends on the estimate. The estimate is still used to choose a model
  by context window, and there it counts the image at zero. A context window
  that is too small then fails at the provider with the provider's own
  error, which is loud and is not a cost.
- **The widening.** A model declaration may state its own ceiling, for
  example `image_tokens: 1500`, so a model with no published ceiling can run
  under a budget. That adds a field to the model declaration, which is
  grammar shared with the interface side. It goes through the one-day
  proposal wait (AGENTS.md, "Decide by these rules, then build") as its own
  slice. The refusal names it as not built until then.

**Stability.** A program that runs today under a `@budget`, sends an image,
and uses a model with no known ceiling will be refused after this change.
The budget it relied on was never held for the image. Under
[what may change](../stability.md), this is a change to what a correct
program does, so the release notes give it its own heading.

## The three tiers

- **Backend:** the estimate a budget checks counts every token the request
  will be billed for. The runtime does the counting, and the interpreter and
  native code both call it, so a built program refuses the same call with the
  same words.
- **Interface:** nothing new is drawn. A page whose action calls an image
  prompt under a budget gets a refusal with the same words. Before this
  change, the same action could overspend without any message.
- **AI:** an agent given an action that sends a picture can no longer
  overspend its declared budget through the picture. The static bound can
  now give an agent's tool a known cost when its model is known.

## Alternatives considered

- **Work out the count from the image's pixel size, per provider.** This
  matches the bill more closely, when the formula is right. It was not
  chosen, because the formulas change and are reported to disagree with what
  providers bill. Any formula that runs low breaks the budget, and a ceiling
  cannot run low. It also needs the image's size, which the static bound
  never has.
- **The largest ceiling of any provider, for every model.** This uses one
  number and no table. It was not chosen, because `gpt-4o-mini`'s 48,169
  tokens would refuse almost every image call on Claude or Gemini, and the
  number is still wrong for an OpenAI-compatible server.
- **Count the image after the call only.** This is what happens today. A
  budget then holds only by luck.
- **Ask the provider's token-counting endpoint before the call.** This is
  exact where it exists. It was not chosen, because it adds a network round
  trip to every image call, Anthropic is the only provider with such an
  endpoint, and replay would have to record it. It is kept as a possible
  refinement for a later slice.

## Slices

1. **The runtime estimate, on both engines.**
   - Add the ceiling table and `image_token_ceiling`.
   - Add `estimate_prompt_tokens(text, images, model)` in `llm_dispatch.rs`.
     The text is counted as today, plus each image's ceiling.
   - Every place that estimates before a call uses it: `prompt_exports.rs`
     (native), and the VM's `prompt/cost.rs`, `prompt/mod.rs`, `voting.rs`
     and `adversarial.rs` (the interpreter).
   - The refusal for an unknown ceiling under a priced budget.
   - The repair retry counts the image again.
   - One test runs an image prompt under a budget on both engines and
     compares the refusal, and the pass of a budget large enough.
2. **The static bound.**
   - `input_bound` adds the ceiling for an image parameter when the prompt's
     model is known at compile time and has one. It keeps `image_input`
     unknown otherwise.
   - Tested in `model_call_bounds.rs`.
3. **`image_tokens:` on a model declaration**, after the grammar proposal's
   wait. Then a model with no published ceiling can run under a budget.

Out of scope: the image paths that native code still refuses (item 402). They
get their counting as each one is built, from the same function.

## Not known yet

- Whether OpenAI's `detail: low` (a fixed 85 tokens) should lower the
  ceiling. Corvid does not send `detail` today, so the provider's default
  (`auto`) applies, and `auto` can choose high.
- The ceiling for GPT-5 models, and for Gemini models before 3. Each is
  checked against the provider's page when slice 1 is built. Any that has no
  published ceiling is refused under a budget, as described above.
