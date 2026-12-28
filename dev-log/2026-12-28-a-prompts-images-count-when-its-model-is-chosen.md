# A prompt's images count when its model is chosen

**What.** Slice 1 of [a prompt's images count in its cost estimate](../docs/proposals/a-prompts-images-count-in-its-cost-estimate.md), readiness 400.

**State:** built and tested on both engines. The compile-time bound (slice 2) and `image_tokens:` (slice 3) are open.

**The item was wrong, and the proposal was rewritten.** The readiness item said a budget checks the text-only estimate before a call. It does not. Both engines charge each call's real cost after the call (`observation_handles::record_llm_usage`, the interpreter's `charge_cost`) and stop at the call that passes the budget. The first draft of the proposal took the item's premise and added a refusal before the call. Reading the dispatch code showed there was no such check to feed, so that refusal and its stability question were dropped. What the text-only estimate really decides:
- which model `requires:` and route selection pick (`select_cheapest_by_requirements` compared models at one token count);
- the estimate recorded for that choice;
- the context-window fit.

The static bound reports an image as unknown, which the priced-budget check skips. The readiness item now says this.

**How.**
- `corvid_ast::image_token_ceiling(provider, model)` is the one table. Each figure is the provider's published ceiling at the detail Corvid sends, with its arithmetic and the page and date it was read from. `largest_image_token_ceiling(provider)` covers a family the table does not list.
- `RegisteredModel::image_token_ceiling` is set from a declaration's `provider:` and `name:`, or from a `corvid.toml` entry's provider and name. `PromptSize { text_tokens, images }` replaces the bare token count in selection. `From<u64>` means every caller that sends no image is unchanged.
- Native: `corvid_prompt_select_by_requirements` takes the prompt's image count, a compile-time constant from its `PromptImage` parameters. The routed call passes the images it read.
- Interpreter: `images_sent(arg_values)` counts in every selection: `requires:`, route arms, progressive stages, ensemble members and stream escalation.
- `runtime/image_tokens.rs` reads a model's ceiling by the name a program uses. After a live call, it holds the provider's count to the text's bytes plus each image's ceiling. A breach goes to standard error and to a `HostEvent` named `corvid.image_ceiling_passed`.

**Decisions.**
- *A ceiling, not a size formula.* The compile-time bound has no image to measure. Published formulas have changed, and bills are reported to differ from them. A ceiling cannot count too few.
- *Claude's tier by version.* Version 4.7 and later counts 4,784 tokens; earlier versions count 1,568. A name whose version cannot be read counts at 4,784.
- *OpenAI at `auto`.* Corvid sends no `detail`, so `auto` applies. A test holds that the adapter sends none.
- *Gemini has no entry.* Gemini 3's figure was not confirmed from Google's page, and earlier models' tile rule has no ceiling. A wrong low figure would be worse than none.

**Found and fixed on the way.** When a provider reported no prompt tokens, the bound charged only `req.rendered.len()`, so a picture was charged as nothing. It now adds each image's ceiling (`unreported_prompt_bound`). A call with no image is charged exactly as before.

**Seen failing first.** `an_image_counts_in_a_route_alike_on_both_engines`, run with the estimate made to ignore images: `describe` went to `small` on both engines, so `left: Some("small") right: Some("large")`. The test passes with the change.

**Reported, not changed.** The reference's `budget.runtime_termination` entry (`docs/reference/core-semantics.md`) says runtime budget stops are not built, but both engines make them. That page is in the documentation session's area and was reported to it.

## Tested

- `cargo test -p corvid-ast --lib`: 37 passed, 4 of them the ceiling table's.
- `cargo test -p corvid-runtime --lib`: 1229 passed. This includes `image_tokens_tests` (5: the route picks for the picture, a model's ceiling by name, the breach recorded, nothing recorded within the ceiling, the unreported count charged with the picture) and `an_image_is_sent_with_no_detail`.
- `cargo test -p corvid-vm --lib`: 350 passed. `cargo test -p corvid-codegen-cl --lib`: 80 passed.
- `corvid-driver --test declared_model_routing`: 4 passed. `corvid-cli` tests `an_image_counts_in_a_route_alike_on_both_engines`, `a_built_program_sends_an_image` and `a_counted_loop_stops_at_its_budget`: each passed.
- `cargo check --workspace --all-targets`: clean, apart from the `standard_tools` warning already on `main`.

**Not tested.** No call reached a real provider, so the ceilings are as published and not measured against a bill. The breach check exists to catch that. Not run on Windows. The full workspace test suite was not run locally; CI runs it.
