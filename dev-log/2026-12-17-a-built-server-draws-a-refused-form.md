### A built server draws a refused form again

**Why.** This is slice 3 of [forms in a built program](../docs/proposals/forms-in-native-code.md). When an action refused a browser's form, `corvid serve` drew the form again holding what was typed. A built server answered only the page that says what to fix. `native_routes.rs` held that one difference by name.

**What changed.**
- `corvid_text::form_values` is now the one reader of form-encoded text. `corvid serve`, the route runner and the action endpoint each split it by hand before. Each now keeps only its own choice for a bad escape: refuse, answer 400, or read nothing. This is its own commit.
- `refused_fields` and the drawing of the page moved from `serve_cmd/refused_form.rs` to `corvid_runtime::refused_form` without change. `corvid serve` calls them there.
- The compiler writes each action's form into the runner's route table as decode plans: the whole-input record, or one plan per parameter.
- The built server keeps a browser's form posted to an action and passes it to the runner's browser answer. It reads no further than one byte past its body limit and hands the request on with the same bytes. The runner draws the page with `refused_form_page`, the function `corvid serve` uses, and answers `400`.

**Decisions.**
- A plan cannot carry a `calc` rule, but a built program refuses every `calc` rule anyway, so every action a built server serves has a plan.
- The new module sits beside `browser_answers` instead of inside it, so it does not collide with #852, which changes that file.

**Tested.** `native_routes.rs::a_browser_is_answered_alike_by_both_servers` now holds three new answers equal on both servers:
- the refused form;
- a page with a blank form, a filled form, a button and an address;
- a form past the body limit, `413` on both.

The rest of `native_routes` (23 tests) and `build_server` (5) pass. The runtime's library tests (801), the code generator's (71), `serve_actions` and `serve_calc_rules` pass. `form_values` has a unit test.

**Not tested.** A form posted with a body that fails partway through, which the server hands on unread. No test sends one.
