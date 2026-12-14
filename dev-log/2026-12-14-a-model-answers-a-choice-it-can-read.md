### A model answers a choice it can read

**Why.** The owner asked for the board's new composer to be tried with a live model, and gave a key for it. The composer's prompt returns a choice with data, `Step`: `Plan(goal)`, `Add(title)`, `Move(to)`, `Say(text)`. With a live model (OpenAI's small one) it failed every message: 0 of 8. The board's tests answer from recorded answers and had hidden it.

**What was wrong, in Corvid and not in the board.**
1. *The model was offered a wrong answer.* A variant is asked for as an object whose `tag` and `type` are optional and fixed. For OpenAI's strict mode every property must be required, so an optional one was offered as "the value or null". The model wrote `"tag": null`. Decoding treats a present `tag` as something to check, so the answer was refused: `at tag: expected "variant", found null`.
2. *The model could not tell the variants apart.* A variant's fields travel by position, and each position was described only by its type. `Plan` and `Add` were both "one string". The model added a card titled with a whole plan.

**What this change does.**
- An optional property with one fixed value is asked for outright in strict mode, never as "the value or null".
- Each position of a variant says the name its field was declared with, and the variant says how it is written (`Plan(goal)`), in the schema every provider is sent.
- The board's prompt says when each step applies, in three lines. Its recorded answers follow.
- `scripts/try_board_with_a_live_model.py` and its hand-started workflow (added with the composer) are how this is checked again.

**Measured, live.** The same eight messages, before and after:

| | OpenAI small model | OpenAI larger model |
|---|---|---|
| Before | 0 of 8 | not run |
| The two fixes | 7 of 8 | not run |
| The two fixes and the prompt's final wording | 7 of 8, then 8 of 8 | 8 of 8 |

The small model's remaining miss was answering "Move to Done" in words where it should have moved the card. A first rewording of the prompt ("Otherwise Say a short reply") made it worse, 6 of 8, and was dropped.

**Decisions.**
- *The names go in the schema, not only in the prompt's text.* Every prompt that returns a choice gets them with nothing written by the author.
- *The four-field shape itself is unchanged here.* Asking a model for a choice in a plainer shape is the larger fix, and belongs with the proposal that a plain choice is its name in JSON (market readiness item 120), extended to choices with data. This change makes the present shape answerable.

**Tested.** The two unit tests that pinned the old shapes now hold the new ones. The board's five tests pass on the reworded prompt's recorded answers. The live runs above.

**Not tested.** Anthropic and Gemini models, live: the names reach them through the same schema, but only OpenAI was run. That is what the hand-started workflow is for, with the repository's own key, once the composer has merged. Native code: it asks for the same schema from the same function, and was not run live.

**The key.** Used from a file outside the repository, read by the test and never printed; the file is deleted. It appears in no file of the repository. The owner was asked to revoke it.

#### Later the same day: Claude could not answer any typed prompt

**Found.** The hand-started workflow ran the same eight messages with Claude Sonnet 5.5 and the repository's own key: 0 of 8, every one a failed call. The check printed only the board's "could not answer", so it was first taught to ask the prompt directly and print what `corvid run` says. The cause: `tool_choice: type "tool" and "any" are not supported for this model`. Corvid got a typed answer from Claude by declaring a tool and forcing the model to call it, and current Claude models refuse a forced call. Every prompt with a typed answer failed on them.

**Fixed.** A typed answer is asked for as JSON output held to the schema (`output_config.format`), through the strict rewrite OpenAI is already sent, and turned back the same way. A shape that cannot be said strictly (a map's values) is a tool the model may call, never forced; if it does not call it, the call fails saying there was no structured answer. A typed stream's items are turned back from the strict form too.

**Measured live, Claude Sonnet 5.5, the same eight messages.** Before: 0 of 8. After: 8 of 8.

**Tested.** The adapter's unit tests: the request for a strict shape, the fallback for a map, reading an answer from text after a thinking block and turning a variant's fields back into an array, and the two failures (not JSON, nothing answered). The 85 model-layer tests.

**Not tested.** Older Claude models, which accepted the forced call: they are documented to support JSON output but were not run. A typed stream with Claude, live. Batches with a typed answer, live. Gemini, live.
