# A live page says a field's rule in the words a posted form says

This page is the record the next release's notes copy under its own heading, because what a page that edits a record in place (`browser state`) shows and hands its script changed for a program that worked on 0.2.7-beta.2. It is not a release's notes by itself.

## What changed

- **A refused value is told what to write.** When a person types, or an assistant sends, a value a field does not take, the page's alert said "Invalid note.". It now says the field's label and the sentence a posted form says for that field: "Note: Write text of 1 to 80 characters.", or the author's words after `else`. This holds for text, choice and `Bool` fields. A bounded `Int` drawn as a slider still says "Invalid level.".
- **Each field's description carries two more keys.** The JSON in a field's `data-record-field` attribute, which `__browser_fields` and `ui.browser_record` pass on, now has `label` and `refused` beside `name`, `schema` and `value`. A program that reads the description and compares it whole sees the new keys; `schema` and `value` are unchanged for a field that is not optional.
- **A record with an optional field is taken.** `browser state` on a record with an `Option` of text, a ranged whole number, a choice or a `Bool` compiled to an error before; it now draws the field. Its schema's `type` is a list, such as `["string", "null"]`, and its `value` is `null` when it holds nothing.
- **`form_for` with values opens holding an optional field's value on `corvid serve`.** It was refused there ("form requires a declared route or action and a record of form fields"); a built server already drew it.

## Who is affected

A program whose page script, test or assistant reads the alert text "Invalid ..." of a live page's text, choice or `Bool` field, or compares a field's description whole.

## What to do

Read the new sentence, or match on the field's `refused` sentence, in place of "Invalid ...". Nothing else is needed: no answer of a server, posted form or JSON body changed.
