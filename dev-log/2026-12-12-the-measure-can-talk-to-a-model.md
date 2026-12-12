### The measure can talk to a model, and stops at its spending limit

**Why.** The scripted harness proved the board, the browser and the result check. What was left before a billed run was the part that talks to a model: the conversation, what each call cost, and the limit. That part is where money is spent and where a mistake costs the most, so it is built and tested against a stand-in before any real call.

**What changed.**
- *`scripts/measure_model.py`.* One conversation with the model about one task: the history is only added to, the model's own content is sent back unchanged, and each call of the model gets its own result. A table of prices per model, and `Spend`, which stops before a call whose worst case could pass the limit.
- *Both arms now run through that conversation.* The actions arm gives the model the board's tools with the descriptions and input schemas `/mcp` lists. The screenshot arm gives it the provider's current computer-use toolset and carries out each member tool on the browser window: look, zoom, click, drag, scroll, type, keys, wait.
- *`scripts/measure_stand_in.py`.* The script that stood in for the model now answers in the provider's shape (tool calls, a stop reason, token counts), so `--scripted` exercises the same conversation a model would.
- *`--model NAME --limit-usd N --out DIR`*, with `--pilot` for one run of the first task in each arm. `--limit-usd` has no default; a model with no recorded price is refused.

**Decisions.**
- *The limit is checked before a call, against the worst case*: the conversation so far, grown by a turn, and a reply of full length. Checking after the call would spend first and stop second.
- *Every token is counted at the full input price, and prompt caching is off.* Caching would make both arms cheaper and the accounting harder to check by hand. The report says so. A later run can turn it on for both arms and say so too.
- *No fallback to another model.* The provider can decline a request and offer to retry on a different model. The measure is of one model, so a declined run is a failed run with its reason.
- *The same loop for both arms.* Steps, the step limit and the log are counted in one place.
- *The provider's library, not hand-written HTTP*, and only a billed run imports it.
- *Three tiers.* Unchanged from the first slice: the harness uses what a served board gives a person and an assistant.

**Found and fixed.** With the stand-in answering at once, the screenshot arm read the page before a click's request had started and clicked a stale position; two of five moves were lost. The screen now waits a moment for a click's effect to start, then for the page to go quiet. A model answers in seconds, so it would not have met this, but the harness must not depend on a slow model.

**Tested.** The scripted run finishes all three tasks in both arms on a real served board, three times in a row. Eighteen unit tests hold: the judging; the step limit; that the spending limit stops before the call that could pass it and that a limit too small for one call makes none; that a model with no recorded price and a limit of nothing are refused; that each call gets its own result, a toolset result carries the toolset's name, a picture goes back as a picture, and the history is never rewritten; that a declined or cut-off reply ends the run with its reason; that the report never calls a scripted run a measurement; and that a model is never run without a stated limit.

**Not tested.** No model has been called. The request has not met the provider's validation: the tool definitions, the toolset's results and the pass-back of the model's own blocks are written from the provider's documentation as read on 2026-12-12 and from a stand-in. The pilot is what tests them, and it waits for the owner to name the model and the limit. The prices in the table were read the same day and must be checked before a billed run.
