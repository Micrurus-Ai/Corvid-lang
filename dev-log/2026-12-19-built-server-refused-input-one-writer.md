# A built server writes a refused input with the one writer

**What.** This is the native half of slice 1 of [one shape for a refused input](../docs/proposals/one-shape-for-a-refused-input.md). The serve half and the shared type (`corvid_public_json::refused_input`) landed in #1050. A built server's runners now build every refused input as typed `Refused` values and write the 400 with `RefusedInput::to_json`, as `corvid serve` does. No answer changes by a byte.

**Second copies removed.**
- `route_runner_exports.rs`: `text_refusal` and `text_refused_entry` are gone. Reading a record from a query or a form builds `Refused::text_as_said` and `Refused::text`, and labels the first refusal with `said`, as serve's `record_from_values` does.
- `action_endpoint_exports.rs`: the held refusals were a JSON body built from the first parameter, plus a list beside it. They are now a list of `Refused`, answered by `RefusedInput::new` under `error_code`. That covers a parameter (`parameter_refusals`), a form field, a body that is no object (`input_not_an_object`), an unknown field (`no_such_parameter`) and one record that is the whole input (`whole_input_refusal`).
- `decoded_rules.rs`: the code a rule's refusal is answered under comes from `error_code(sent, OnlyOwn)`, where it was a string at each call. The rules a decode passed over are added with `AlsoRefused::add_to_input`, where they were patched into a JSON value.

What is sent is now named by `Sent` everywhere: `Query`, `Form`, `Body`, `ActionJson`, `ActionParameter`, `ActionForm`, chosen as serve chooses it.

**Tested.** Run before the push:
- `corvid-cli`: `native_route_calc_rules` (one program's refusals compared on both servers), `native_routes` (28), `built_server_tables`, `built_server_live`, `a_form_takes_money_and_a_time`, `a_route_and_an_approval_refuse_alike`;
- `corvid-driver`: `calc_refinements`, `native_forms`, `action_forms`, `text_that_is_not_blank`;
- the runtime's unit tests (859) and `cargo check --workspace --all-targets`.

**Not tested.** The whole suite; CI runs it.

**Left for the shared crate's owner.** The built server no longer calls `parameter_refused`, `whole_input_refused`, `whole_input_refused_every`, `refused_under`, `not_an_object`, `unknown_parameter`, `invalid_body`, `rules_refused`, `describe_as_first`, `AlsoRefused::add_to_answer`, `refused_text_entry` or `refused_rule_entry`. Those that nothing else calls can be removed.
