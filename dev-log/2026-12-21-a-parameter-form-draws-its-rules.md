# A form brought back for an action's parameters draws their rules

Readiness item 237, found while fixing item 236.

**What was wrong.** When a browser's form to an action that takes one field per parameter was refused, both servers drew the form again from each parameter's type alone: `corvid_runtime::refused_form` built every parameter's field with `rule: None`. `copies: Int where between(1, 9)` came back as a number control with no `min` and `max`, and `note: String where not_blank` as a field that was not `required`, where the same rules on a record's fields draw both. The server still checked every value, so nothing wrong was accepted; the browser just could not stop the same mistake a second time.

**What.**

- `FormInput::Parameters` now carries `Vec<FormField>`, each with its rule, where it carried `(name, type)` pairs. `FormField::parameter(name, ty, rule)` in `browser_forms.rs` is the one way a parameter becomes a field of its form (a parameter has no `shown as`, so its label is made from its name), and the control is drawn by `control`, the one function that draws a record's field.
- `corvid serve` (`serve_cmd/refused_form.rs`) takes each parameter's rule from `ActionEndpoint::rules`, the rules its parameters are read holding since #1068.
- A built server (`ffi_bridge/browser_answer_exports.rs`) takes it from the action's entry of its route table (`ActionEntry::parameter_rule`, reading `TextParam::rule`), the same rule it reads the parameter holding. The route table did not change: both lists in it are written from the same parameters by the compiler.

No second derivation of a rule was added: each server draws the rule it checks with.

**Three tiers.** The backend's rule, declared once on the parameter, now reaches the interface's control too, so the browser refuses what the server will refuse before a round trip. An assistant calling the action is unchanged: it already gets the refusal's entries.

**Tested.** On Linux (WSL), 2026-12-21.

- Seen failing first: the new test `a_form_brought_back_draws_each_parameters_rule_on_both_servers` (in `a_ruled_parameter_is_refused_alike_on_both_servers.rs`) was run with the fix reverted. It failed at the range check: both servers drew `<input required type="number" step="1" ... name="copies" value="30">`, with no `min` and `max`, and `note` with no `required`. With the fix it passes. It posts `copies=30&note=++` from a browser to `print_copies(copies: Int where between(1, 9), note: String where not_blank)` on `corvid serve` and on a built server, compares the two pages whole, holds the `min`/`max` and the `required` with its `pattern`, the sentence under each field, and that the controls are exactly those drawn for a record `CopiesOrder` with the same rules on its fields.
- `cargo check -p corvid-runtime -p corvid-cli --all-targets`: passed, no warning.
- `corvid-runtime --lib`: 873 passed, 2 skipped.
- `corvid-cli` tests `a_ruled_parameter_is_refused_alike_on_both_servers`, `a_refusal_says_one_sentence_on_both_servers`, `a_refused_form_keeps_its_button_on_both_servers`, `serve_actions`, `serve_failure_pages`: 37 passed.
- `native_routes`, the refused-form test (`a_refused_route_form_comes_back_alike_from_both_servers`): 1 passed. The rest of `native_routes` was not run.

**Not tested.**

- No browser was driven: the page is held as the HTML both servers send. The controls are the ones a record's fields already get, which were checked in a browser when they shipped.
- The workspace's full suite, macOS and Windows: CI runs them.

**Found and filed.** Nothing new.
