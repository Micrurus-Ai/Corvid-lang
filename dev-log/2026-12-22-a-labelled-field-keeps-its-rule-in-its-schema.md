# A labelled field keeps its rule in its schema

Readiness item 239 (#1141).

**What was wrong.** The one place a field's JSON Schema gets its label, `corvid_field_name` in `crates/corvid-abi/src/openapi.rs`, wrote the label over the property's `description`. `write_bounds` had already put the rule there in words (a `Decimal`'s range or places, or the author's `else` words), so a labelled field lost its rule from the schema: `amount: Decimal shown as "Amount" where between(0.01, 100000)` was described as `Amount`. The `pattern` and `x-corvid-` keys stayed, so a validator still checked it; a person or an assistant reading the schema was not told what to write.

**What.** The label is the property's `title`, which is what JSON Schema has a title for, and the description is left as the rule's writer made it. So a labelled field is described exactly as the same field unlabelled.

- A label with no rule in words is a `title` alone, with no `description`. An empty or repeated description would tell a reader nothing more.
- A rule with `else "..."` is described in the author's words, as the refusal says them. That was already `write_bounds`' doing; it is now no longer overwritten.

**One writer.** Every published schema of a field goes through this function: `component_schemas` (the OpenAPI document's `components/schemas`, served by `corvid serve` and written by `corvid contract`), `action_input_schema`, and the MCP tool schemas built from both in `assistant_endpoint.rs`. The generated clients (`crates/corvid-abi/src/sdk_gen`) read neither a field's description nor its label. No rule-to-words mapping was added: the description still comes from `ContractBounds::rule_message` or `DecimalRule::in_words`, the phrase the refusal sentence is also made from. A built server publishes no schema, so there is no native half.

**Words.** The item quoted the refusal sentence ("Write a number between 0.01 and 100000.") as what the description should say. The description an unlabelled field has today is the same rule in the same phrase, without "Write" and the full stop, after the type's own description (`an exact decimal number written as a string, such as "19.99"; a number between 0.01 and 100000`). The task was to stop the label hiding it, and an unlabelled field's schema keeps what it has, so that is what a labelled field now gets.

**Tested.**

- `app_contract::tests::a_labelled_field_keeps_its_rule_in_its_schema` holds `title` and `description` exactly for a labelled ruled `Decimal`, the same field unlabelled, a labelled field with no rule, a labelled `Int` with `else` words, and an unlabelled `Int` with a range; that the label leaves `minimum`, `maximum` and `x-corvid-minimum` alone; and that the OpenAPI document carries the same properties. It failed before the fix (the labelled `Decimal` was `(None, Some("Amount"))`) and passes after.
- `serve_actions::every_offered_tool_has_an_object_schema_at_its_top_level` held the old behaviour (`description` was the label on the MCP tool schema); it now holds `title` and no `description`.

**Not tested.** No real model was shown the new schema. A labelled field with a rule in words was not put through `tools/list` on a running server; the MCP test's labelled field has no rule, and the rule's words come from the same `component_schemas` the unit test holds.
