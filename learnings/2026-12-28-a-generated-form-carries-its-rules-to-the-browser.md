# A generated form carries its rules to the browser

A form made by `form_for` now tells the browser more of what each field's rule says, from the one declaration of the rule.

- **A text's longest length is held before sending.** `name: String where len_between(2, 20)` gives its field a `pattern` for both lengths. Text of 21 characters is not sent, and the field says "Write text of 2 to 20 characters.", the server's sentence or your words after `else`. Characters are counted as the server counts them, so twenty emoji fit; nothing typed or pasted is cut short, and there is no `maxlength`. A box of several lines (a text that allows more than 100 characters) is checked by the page's forms script.
- **The amount a refusal shows is one the field accepts.** `tip: Decimal where at_most_places(1)` is told "Write an amount such as 12.5.", `at_most_places(0)` is shown `12`, and `between(100, 200)` is shown `100`, in the form and in the server's refusal of a form or a JSON body. A field held to a `calc` of your own is shown no example: "Write an amount in digits, with a point before any decimals."
- **A refused field is marked wherever the refusal is shown.** When a page shows a refusal without loading again (a form on a page with a live connection, a form in a `data-corvid-form-region`), each refused field gets `aria-invalid="true"` and its sentence under it, tied to it by `aria-describedby`, and focus moves to the first one, as on the refused form the server draws again. A form in a region now says each refused field's label and sentence where it said "Request failed. Try again."

All of it is the same on `corvid serve` and on a built server. The [field rules reference](../docs/reference/field-rules.md#where-a-rule-is-checked) lists what each rule gives its control.
