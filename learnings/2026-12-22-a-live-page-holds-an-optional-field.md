# A live page holds an optional field

A page that edits a record in place (`browser state profile = initial`) now takes a record with an optional field: an `Option` of text, a whole number with a range, a choice of plain options or a `Bool`, with the same rule a posted form holds it to.

```corvid-fragment
type Profile:
    name: String where len_between(1, 40)
    note: Option<String> where len_between(1, 80)
    age: Option<Int> where between(0, 150) else "Write an age from 0 to 150"
    shade: Option<Shade>
```

Bind it as any field, `ui.field("Note", bind profile.note)`. The control keeps its label and is never `required`. Emptying it leaves the field holding `None`, as an empty control on a posted form does. An optional whole number is a number field with the rule's `min` and `max`; an optional choice or `Bool` is a list whose first option is empty.

A value the rule refuses is told the sentence the posted form says for that field, in the page's alert: "Note: Write text of 1 to 80 characters.", or the author's words after `else`. This now holds for every text, choice and `Bool` field on a live page, optional or not; before, the page said "Invalid note.". A bounded `Int` drawn as a slider still says "Invalid age." (readiness 275).

An assistant given the page's action sends `null` for a field that holds nothing; the field's schema is its inner type's, rule included, that may also be `null`.

A form drawn with `form_for(target, initial, label)` whose record holds an optional field also opens on the interpreter now (`corvid serve`, `corvid test`). It was refused there ("form requires a declared route or action and a record of form fields") and drawn only by a built program.

An optional field cannot yet be bound to `ui.local_slider`, `ui.checkbox`, `ui.segmented_choice`, `ui.record_swatch`, a projection or an `if` condition; each is refused (readiness 275).
