# A built server refuses a ruled parameter with `400`

The built server's half of [a rule on an action's own parameter answers 400](2026-12-20-a-ruled-parameter-is-refused-with-400.md), in the same pull request. With it, `corvid serve` and a server built with `corvid build --target=server` answer a call that breaks a parameter's rule alike, as JSON and as a form, so the item is done.

**What.** The route table a built server reads now carries each action parameter's rule. `RunnerParam` replaces the `(name, shape)` pair in `RunnerAction.params` with a named struct that adds `rule`, taken from the lowered parameter's `refinement` and written into the table as the `Refinement`'s serde form. The runner reads it as `TextParam.rule`, defaulting to none, so a table written before this change reads as before. Then:

- JSON: the rule goes to `decode_parameter_every_refusal`, the one reader `corvid serve` uses, through `native_parameter_from_json_every_refusal`.
- A form: once the text reads as the parameter's type, `parameter_refinement_violation` holds it to the rule, and a refusal is held with the others, as `Refused::text_by_rule`. A list is refused whole and names no single text, as `corvid serve`'s `request_text::refused_by_rule` does.

No second check: both servers call the same two functions in `corvid-public-json`.

A record's field is not affected. Its rule travels in the record's decode plan, as before.

**Tested.**

- `crates/corvid-cli/tests/a_ruled_parameter_is_refused_alike_on_both_servers.rs`: 21 calls to both servers, compared whole. They cover `between` on an `Int` and a `Decimal` at each bound and past it, `len_between` on text and on a list, `not_blank`, two refused parameters at once, and an action whose one parameter is of a plain type, each as JSON and as a form. With the three changed source files set aside, the first refused call failed: the built server answered `500 handler_failed`, and `corvid serve` answered `400` with the entry. With them, it passes.
- `serve_actions`, `native_routes`, `native_route_calc_rules`, `a_refused_form_keeps_its_button_on_both_servers`, `declared_field_labels`, `serve_a_range_on_a_decimal` and `built_server_undo`; `corvid-runtime`'s action tests; `cargo check --workspace --all-targets`.

**Not tested.** A browser's form brought back for a refused parameter on a built server is compared only as the JSON answer here; drawing it without the rule's `min` and `max` is item 237, on both servers. A job or durable run with a ruled parameter. Postgres, as no table is involved.
