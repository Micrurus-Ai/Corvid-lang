# A live page holds an optional field

Readiness item 257 (issue #1144). Item 238 let a built-in rule go on an `Option` and made `form_for` draw such a field, but a page that edits a record in place (`browser state profile = initial`) still refused the record: the checker's `valid_browser_record` and the runtime's `browser_fields` took only a text, a truth, a choice or a ranged `Int`. The same record now works on both, from one declaration.

## The decision: how an optional field is described to the page script

The page script is handed each field as JSON in a `data-record-field` attribute, and the same JSON schema is what an opted-in assistant is shown. The criteria: an assistant reading the schema learns exactly what the field takes; no second copy of a rule or a sentence; both servers say the same; the person's control behaves as the posted form's does.

- **A flag beside the schema** (`"optional": true`, schema unchanged). The page script could read it, but an assistant shown the schema would be told the field is required text and refused for sending `null`. It fails the first criterion.
- **`anyOf: [inner, {"type": "null"}]`.** Correct JSON Schema, but every reader in the page script (the control choice, the swatch's and projection's type checks) would have to look inside an `anyOf`.
- **The inner type's schema with `"null"` added to its `type`** (chosen): `{"type": ["string", "null"], "minLength": 1, "maxLength": 80}`. JSON Schema applies `minLength`, `minimum` and the rest only to a value of the type they describe, which is exactly a rule on an `Option`: it holds the value when there is one. A choice also lists `null` in its `enum`, since `enum` is checked on every value. Readers that compare `type` with one name find no match for an optional field, so a swatch, a projection or a condition refuses it rather than misreading it.

The description is built by one function, `described_field` in `corvid_runtime::browser_forms`, called by the interpreter and by a built program alike. It also now carries the field's `label` (its `shown as`, or the label made from its name, as a form's control has) and `refused`, the sentence a posted form says for that field, from `Why::message`, the one writer of refusal words. The page script shows "Label: sentence" in its alert for a value it refuses. That is the sentence a person sees under the same field on a posted form, so the two never drift; it replaces "Invalid note." for every text, choice and `Bool` field, optional or not. A release note says so (`docs/releases/next-a-live-page-says-the-rules-sentence.md`).

## The controls

`ui.field` places a slot that the page script fills from the schema. An optional text is the same text box. An optional whole number is a number field (`step="1"`, the rule's `min` and `max`), since a slider has no empty position. An optional choice is a list whose first option is empty, and an optional `Bool` a list of empty, `true` and `false`, as `form_for` draws one. None is `required`; each keeps the `<label>` it is drawn inside. Emptying the control gives `null`, as an empty control on a posted form gives `None`.

The checker accepts the same set (`valid_browser_value`, and `corvid_ast::browser_integer_range` for the safe range a page script's number holds exactly, now the one copy both the plain and the optional `Int` use). A slider, checkbox, segmented choice, swatch or `if` condition bound to an optional field is refused by the checker as before; a projection refuses one by name when it mounts. Those are a narrowing, filed as 275.

## Found on the way

`form_for(target, initial, label)` on a record holding an optional field was refused on the interpreter ("form requires a declared route or action and a record of form fields") and drawn by a built program. The interpreter handed the drawing its own tagged JSON for an `Option` (`{"tag": "some", ...}`), though the drawing's comment says it is handed public JSON, which is what native code hands it. It now encodes each value as public JSON with its type (`encode_public_json`), for `form_for`, `button_for`, `address_for` and the fields a page script reads. Fixed in its own commit, with `native_forms::a_form_opens_holding_optional_values_alike_on_both_tiers`, which failed before on the interpreter.

## Tested

RESULTS

## Not tested

NOTTESTED

## Filed

- 275: an optional field reaches only `ui.field`, `ui.value` and `ui.record_text`; a slider, checkbox, segmented choice, swatch, projection or condition refuses it, and a non-optional slider still says "Invalid level." with no sentence.
