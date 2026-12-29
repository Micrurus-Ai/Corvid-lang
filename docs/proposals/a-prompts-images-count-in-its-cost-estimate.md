# A prompt's images count in its cost estimate

Status: slice 1 built 2026-12-28; slices 2 and 3 open. Readiness item 400.

## What is wrong

Corvid holds a `@budget` in two places. Neither counts a prompt's images
correctly.

**At compile time.** An agent whose worst-case cost bound is over its
`@budget` does not compile (`budget.compile_time_ceiling`, checked in
`crates/corvid-driver/src/pipeline/priced_budgets.rs`). A prompt that takes
a `PromptImage` makes that bound unknown (`image_input` in
`crates/corvid-types/src/effects/cost/model_calls.rs`). An unknown bound is
skipped. So a budgeted agent that sends a picture is never checked at
compile time, even when its model and prices are declared. The application
contract publishes its cost as unknown too, so a caller or an agent choosing
the action has no cost to read.

**While running.** Both engines charge each call's real cost after the
call, read from the provider's own token count, which includes the image.
The run then stops at the call that passes the budget. That part is right,
and this proposal does not change it. Before the call, though, the runtime
estimates the prompt's tokens from its text alone (`estimate_tokens`,
characters over four), and the image counts for nothing. That estimate
decides three things:

- **Which model a route picks.** `select_cheapest_by_requirements` in
  `crates/corvid-runtime/src/models.rs` compares models at the same prompt
  token count. Image tokens differ by a factor of 30 between models.
  `gpt-4o-mini` counts one image at up to 48,169 tokens, `gpt-4o` at
  1,445. So the model that is cheapest for the text can be the dearest for
  the picture.
- **The cost estimate a routing report and the trace record** for the
  selection.
- **Whether the prompt fits a model's context window** when history is
  trimmed.

**A correction to the readiness item.** Item 400 says a budget checks the
estimate before the call. No such check exists. The runtime budget is
checked against what each call actually cost, after the call. The item is
corrected when this slice lands.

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

@budget($0.005)
agent caption(path: String) -> String:
    return match io_read_image(path):
        Ok(photo) -> describe(photo)
        Err(_) -> "no picture"
```

Today this compiles. Its bound is unknown because of the image, so nothing
is checked. Claude Sonnet 4.5 is on Anthropic's standard tier, so one image
costs at most 1,568 tokens, which is $0.0047 at $3 a million. With up to 300
tokens of answer at $15 a million ($0.0045), one call can cost about
$0.0093, nearly twice the budget. The run stops only after that call is
paid for.

After this change, the bound counts the image at its ceiling, so the bound
is known and over the budget. The agent does not compile:

```
error: cost: $0.0093 > $0.0050 budget, with its model calls priced at their declared prices (prompts: describe)
  the image `photo` is counted at 1568 tokens, the most `claude-sonnet-4-5` counts for one image
```

(The figure in the message is approximate here. The real one adds the
prompt's text and framing.)

## The rule: count each image at its model's ceiling

Every provider publishes how it counts an image's tokens. Each rule has a
largest count one image can reach, because the provider shrinks a large
image to fit. Corvid counts every image at that **ceiling**, in all three
places: the compile-time bound, the runtime estimate and the contract.

Why a ceiling and not a count from the image's size:

- **The compile-time bound cannot know the size.** It is computed before any
  image exists. A ceiling is the only number that lets it be known at all.
- **One number everywhere.** The compiler, both engines and the contract
  read the same function, so they cannot disagree.
- **A ceiling never counts too few.** A size formula that is a few tokens
  low breaks the bound. Providers have changed their formulas: Anthropic
  moved from width × height / 750 to 28-pixel patches. Developers report
  bills that differ from the published formula, for some OpenAI and Gemini
  models.
- **The cost of counting too many is small and visible.** Counting at the
  ceiling over-counts a small image. In the runtime estimate this can only
  push a route toward a model that is cheaper for pictures. At compile time
  a bound that is too high says so, and names the image's ceiling.

### Where the ceilings live

The ceilings are one table in `corvid-ast`, beside the model declaration's
price fields, behind one function:
`image_token_ceiling(provider, model_name) -> Option<u64>`.

- `corvid-types` reads it for the bound, and `corvid-runtime` reads it for
  both engines. Both crates already depend on `corvid-ast`.
- A model is matched by its declared `name:`, the id its provider knows it
  by. The longest family the table lists that equals the name, or that the
  name begins with followed by `-`, is the one that applies. So
  `gpt-4o-mini-2024-07-18` is `gpt-4o-mini`, not `gpt-4o`.

**Every entry is a true upper bound.** It is the largest count the
provider's rule can reach for the detail level Corvid sends, never a typical
count. Each entry records three things beside it:

- the page it was read from;
- the date it was read;
- the arithmetic that gives the number.

The figures below were read on 2026-12-28 from
[OpenAI's images and vision guide](https://developers.openai.com/api/docs/guides/images-vision)
and [Anthropic's vision page](https://platform.claude.com/docs/en/build-with-claude/vision).
The Gemini figures are checked against Google's media-resolution page when
slice 1 is built.

**Anthropic** (28 × 28-pixel patches)

| Models | Ceiling | Arithmetic |
| --- | --- | --- |
| Claude 4.7 and later (the high-resolution tier) | 4,784 | the tier's visual token budget |
| Earlier Claude models (the standard tier) | 1,568 | the tier's visual token budget |
| A Claude name whose version cannot be read | 4,784 | the larger tier |

**OpenAI, patch-based models** (32 × 32-pixel patches)

Corvid sends no `detail`, so `auto` applies to every OpenAI model, and the
ceiling is the patch budget `auto` allows times the model's multiplier,
rounded up.

| Models | Ceiling | Arithmetic |
| --- | --- | --- |
| `gpt-6-astra`, `gpt-5.6-sol`, `gpt-5.6-terra`, `gpt-5.6-luna` | 36,000 | `auto` keeps the original size, limited only by the 30,000-patch refusal: 30,000 × 1.2 |
| `gpt-5.5` | 12,000 | `auto` is original, 10,000 patches × 1.2 |
| `gpt-5.4`, `gpt-5.4-mini`, `gpt-5.4-nano` | 3,000 | `auto` is high, 2,500 × 1.2 |
| `gpt-5.2` | 7,373 | 6,144 × 1.2 |
| `gpt-4.1-mini` | 9,954 | 6,144 × 1.62 |
| `gpt-5-mini` | 36,000 | no budget published: 30,000 × 1.2 |
| `gpt-5-nano` | 45,000 | no budget published: 30,000 × 1.5 |
| `gpt-4.1-nano` | 73,800 | no budget published: 30,000 × 2.46 |
| `o4-mini` | 51,600 | no budget published: 30,000 × 1.72 |

**OpenAI, tile-based models**

At high or `auto`, the image is fitted within 2048 × 2048 and its shortest
side brought to at most 768. That makes at most 2 × 4 = 8 tiles of 512
pixels.

| Models | Ceiling | Arithmetic |
| --- | --- | --- |
| `gpt-5.1`, `gpt-5` | 1,190 | 70 + 140 × 8 |
| `gpt-4o`, `gpt-4.1` | 1,445 | 85 + 170 × 8 |
| `gpt-4o-mini` | 48,169 | 2,833 + 5,667 × 8 |
| `o1`, `o1-pro`, `o3` | 1,275 | 75 + 150 × 8 |

**Other providers**

| Provider | Ceiling |
| --- | --- |
| Gemini 3 | 1,120, the default image resolution. To be confirmed at build. |
| Gemini before 3 | No published ceiling: 258 tokens per 768-pixel tile, with no stated limit on the number of tiles. |
| Ollama | Not needed: it bills nothing. |
| An OpenAI-compatible server | None published. |

A test sends an image through the OpenAI adapter and holds that the request
carries no `detail`. If Corvid ever sends one, the ceilings must change with
it.

### When no ceiling is known

This covers an OpenAI-compatible server, Gemini before 3, and a model family
the table does not list.

- **At compile time,** the bound stays unknown, as it is today, with the
  reason `image_input` naming the model. Nothing new is refused: an
  unknown bound is held by the run's own budget, as the priced-budget check
  already says.
- **While running,** the estimate counts the image at the largest ceiling of
  the model's provider when the provider is known. For an unknown provider
  it counts the image at zero, as today. The provider then rejects a prompt
  that is too long with its own error, and the call is charged its real
  cost after it runs.
- **The widening** is a model declaration that states its own ceiling, for
  example `image_tokens: 1500`. That adds a field to the model declaration,
  which is grammar shared with the interface side. It goes through the
  one-day proposal wait as its own slice. Until then, the compile-time
  message for an unknown image bound says that a model with a known ceiling
  would make the bound known.

### When a provider changes its ceiling

A ceiling can go stale. If a provider raises its limit and the table is not
updated, the table's ceiling is too low. The compile-time bound is then
unsound for that model. Corvid catches this on a real call.

After every call that sent an image, the provider reports the prompt's real
token count. The runtime compares it with an upper bound for the whole
request: the text's bytes (a tokenizer makes at most one token per byte, the
bound streamed calls already use) plus each image's ceiling. If the real
count is higher, the ceiling is stale. The runtime then:

- writes one loud line to standard error and an event to the trace, naming
  the model, the table entry and both counts;
- charges the real count, as it does today, so the run's budget stays true.

A test holds this check with a fake provider that reports more tokens than
the ceiling allows.

## Stability

Two changes reach a program that works today.

- **A budgeted agent that sends an image, whose model has a known ceiling,
  and whose worst case passes its budget, stops compiling.** The stability
  page's rule "New refusals" applies: the compiler starts refusing something
  that was a mistake all along. That agent could already pass its budget,
  and the run would have stopped only after paying. It is a fix, so it is
  listed in the release notes under what was fixed, with its own heading
  that gives the message.
- **A route between models may pick a different model for an image prompt,**
  because it now compares what each model charges for the picture. This
  changes which model answers, so it gets its own heading in the release
  notes too. It changes no type and no answer's shape. The routing report
  already records which model was chosen and why, and it now records the
  image's tokens in the estimate.

Neither is a change of meaning under the stability page. The first refuses
what could not hold its declared budget. The second makes a cheapest-model
route pick what is actually cheapest.

## The three tiers

- **Backend:** the compile-time budget now covers vision prompts. A route
  chooses the cheapest model for the whole request. The interpreter and
  native code read the same function.
- **Interface:** an action that sends a picture gets a known cost in the
  application contract, which a page can show before the person submits.
- **AI:** an assistant given that action can read its cost bound before
  calling it, and the action's `@budget` is checked at compile time like
  any other.

## Alternatives considered

- **Work out the count from the image's size, per provider.** This matches
  the bill more closely when the formula is right. It was not chosen
  because the compile-time bound has no size to use, and a formula that
  runs low breaks the bound. A size-based estimate could later be added for
  runtime routing alone. It would be filed if a route is shown to choose
  badly because of over-counting.
- **One ceiling for every model.** This would need no table. It was not
  chosen because the right number is 73,800, which would count a Claude
  image at 15 to 47 times its real cost and refuse almost every budgeted
  vision agent.
- **Refuse an image prompt with an unknown ceiling under a `@budget`.** This
  was in this proposal's first draft, which assumed a check before each
  call. Since the run's budget is held by real cost after each call, a
  model with no ceiling is no less safe at run time than today. The
  compile-time bound already reports itself unknown, so a refusal would
  add breakage without adding safety.

## Slices

1. **The ceiling table and the runtime estimate, on both engines.**
   - Add `image_token_ceiling` in `corvid-ast`.
   - Add `estimate_prompt_tokens(text, images, model)` in `llm_dispatch.rs`,
     and use it wherever a prompt with images is estimated: native
     `prompt_exports.rs`, and the interpreter's `prompt/cost.rs` and
     `prompt/mod.rs`.
   - Add the stale-ceiling check after each call.
   - Add the test that the OpenAI adapter sends no `detail`.
   - One test, `an_image_counts_in_a_route_alike_on_both_engines`, runs the
     same image prompt, with a route between two priced models, on the
     interpreter and as a built program. It compares the model each picks
     and the estimate each records. One model is cheaper for text and the
     other for the picture, so today's choice and the new one differ.
2. **The compile-time bound.**
   - `input_bound` adds the image's ceiling when the prompt's model is
     known at compile time and has one. Otherwise `image_input` stays
     unknown and names the model.
   - Tested in `model_call_bounds.rs`, with a driver test for the
     compile-time refusal shown above.
3. **`image_tokens:` on a model declaration,** after the grammar proposal's
   wait.

### Slice 2 as built (2026-12-29)

- The pricer reads the ceiling, not the prompt. A call records how many
  images it sends (`ModelCall::images`), and the bound adds each image at
  the ceiling of each model the call can reach (`Pricing::image_tokens`),
  since a `route` can reach models with different ceilings.
- One reading of a declared model's ceiling,
  `corvid_ast::declared_image_token_ceiling`, which the runtime's routing
  and the contract's prices both call. A served contract takes its
  runtime's own `image_token_ceiling`, so a deployment's catalog is
  followed too.
- The template's `{photo}` counts as `[image]`, the text both engines
  write there (`prompt_template::IMAGE_IN_TEXT`). Before, an image
  argument also made the text unbounded.
- A free model needs no ceiling: its images cost nothing.
- Every call of a prompt is counted as sending its images, the later
  stages of an adversarial check included. Those stages send text only,
  so this can only over-count, which keeps the bound sound; counting
  them exactly needs the stage prompts' own parameters, filed with no
  urgency since the bound stays an upper bound.

Out of scope: the image paths that native code still refuses (item 402).
Each takes its count from the same function as it is built.

Also filed: the reference's `budget.runtime_termination` entry says runtime
budget stops are not built, but both engines already make them. That entry
is in the documentation session's area and has been reported to it.
