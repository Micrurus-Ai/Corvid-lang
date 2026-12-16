### The line to paste for an unrecorded answer says it is a template

**Why.** When a prompt asks something no answer is recorded for, the log offers a line to paste. Its answer is a template: empty text, zero, or the first variant of a choice. For a choice the template looks like a real answer. An AI tester's log offered `"variant":"Travel"` for "New keyboard"; pasted as it is, a keyboard is recorded as Travel and nothing fails. The reference page said the line is a template; the message did not (issue #712, readiness item 187).

**What this change does.** The message says to add the line "after changing its answer" and that the answer shown is a placeholder. When the whole answer is one choice, it names the choices: "a placeholder, the first of Travel, Meals, Equipment, Other". The reference page says the same.

**Considered.** A placeholder that cannot be read as an answer, such as `"<choose one>"`, would fail loudly when pasted unedited. It would also stop the line being valid for the shapes where the template is most useful, a record with several fields, so the line stays readable and the message carries the warning.

**Tested.** A new unit test holds the wording for a choice written as a list of names, and for text. The runtime's 17 recorded-answer tests pass.

**Not tested.** The message for a `choice` as the compiler writes its schema, which is alternatives that each fix a `variant`: the code reads that shape, and no test here builds one. The message through `corvid serve` by hand.
