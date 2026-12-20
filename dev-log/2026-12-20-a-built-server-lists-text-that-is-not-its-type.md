# A built server lists a field whose text is not a value of its type

Readiness item 233, the built server's half, on the branch of [one sentence for every refusal](2026-12-21-one-sentence-for-every-refusal.md).

**What was wrong.** A form or query field of a type read from exact text (a `Decimal`, a time value, a plain choice) whose text was no value of that type (`price=12,50`, `course=Soup`) was answered differently by the two servers. `corvid serve` reads each field as its type as it goes and lists it in `refused`, so the form comes back with the sentence under the field. A built server turned the text into JSON by its shape, and found that the JSON was no `Decimal` only when it decoded the whole record through its plan. It answered with the sentence in `detail` and no `refused` list, so no form came back. When another field was refused too, it did not name this one at all. An action's parameter sent as a form field had the same gap.

**The fix.** `ffi_bridge/text_reads_as_its_type.rs` asks the one public JSON decoder whether a field's JSON is a value of its declared type, through a builder that builds nothing, so the check allocates no native value and gives the reason the decode that follows would give. `text_record` asks it for each field before the field's rule, and the action reader asks it for a form parameter. A refused field is listed with the others, through `text_refused`, the same entry a text not of the field's shape gets.

**Tested.**

- `text_that_is_not_a_value_of_its_exact_type_is_listed_on_both_servers`, un-ignored: an amount with a comma, an amount left empty, a course the choice does not have, and all three beside a value a rule refuses, answered alike by both servers. All three tests in its file pass.
- `a_ruled_parameter_is_refused_alike_on_both_servers` gains an action parameter typed `12,50`. Without the action reader's change, the built server answered `detail` without `refused`; with it, both answer alike.
- The both-servers suites that read request text: `native_routes`, `native_route_calc_rules`, `a_refused_form_keeps_its_button_on_both_servers`, `a_refused_entry_names_its_field_alike_on_both_servers`, `declared_field_labels` and `serve_a_range_on_a_decimal`.

**Not tested.** A path segment that is no value of its type: a path is one value, and both servers answer it `400` without a list, as before. A browser drawing the form brought back: only the JSON answer is compared.
