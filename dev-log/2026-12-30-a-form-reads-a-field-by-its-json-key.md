# A form reads a field by its JSON key

Issue 1616, readiness 1121. A captcha names its own field (`cf-turnstile-response`), and a form and a query ignored `@json(key: "...")`, so no program could verify one. [The proposal](../docs/proposals/a-form-reads-a-field-by-its-json-key.md) has the design and the list of what changes.

**Found by running one program on both servers.**

- `corvid serve` read a form by the Corvid name only. A built server refused both names: it read by the name and then decoded the record by the key, so every form and every query with such a field failed.
- `form_for` with values, `button_for` and `address_for` stopped the page with an error for such a record, on both. They looked up the value's public JSON, which is by key, by the Corvid name.
- OpenAPI and the TypeScript client already published and sent the key.

**What changed.** `IrField::key` is asked in every one of those places. `corvid_public_json::request_names` is the one rule both servers read by: a field's text is under its key, and a text under the Corvid name is brought to it. A refusal's `path` is spelled by `push_path_key`, as a JSON body's is, and the page script that marks a field from a JSON refusal reads that spelling. A form cannot be sent a field whose key is one of the form's own names; the compiler says so.

**Decided.** The Corvid name is still read. Reading the key alone would stop pages open during an update, kept links and Python clients already generated, and for an optional field in silence. Both names in one form are refused as one field given twice.

**Made stronger on the way.** A `calc` rule's refusal made its label from the key, in a JSON body too. It now says the field's label, as every other refusal does.

**Tested.**

- New: `a_form_reads_a_field_by_its_json_key_on_both_servers`, one program on `corvid serve` and on a built server, each answer compared whole. With the source before the change it fails at the first form sent by the key. `no_field_of_a_form_can_be_sent_under_a_name_the_form_keeps` fails before too. Unit tests of the shared rule.
- Also passed: `cargo check --workspace --tests`; corvid-public-json lib (122); corvid-runtime lib tests on forms (42); corvid-vm lib; grammar drift; the driver's `action_forms`, `blank_forms`, `native_forms`, `an_address_the_compiler_checks` and `book_snippets_compile`; the CLI's `native_routes` (29), `serve_actions` (25), `serve_calc_rules`, `native_route_calc_rules`, `serve_failure_pages`, `act_command`, `act_remote`, `declared_field_labels`, `a_rule_asked_before_storing_answers_the_caller` and five more that ask both servers for a refusal or a form; and the launch check's pull request gates.

**Not tested.** The page script's reading of a path such as `["cf-turnstile-response"]` was not run in a browser, only its reading of the path in Node. No real captcha service was called. Windows and macOS are left to CI, as is the full suite.

**Found.** The pull request lists what else was met on the way.
