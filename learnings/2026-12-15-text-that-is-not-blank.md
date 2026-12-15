# 2026-12-15: `not_blank`, for text that is more than spaces

A length counts a space as a character, so `"   "` passes `len_between(1, 80)`. Say that text must not be blank:

```corvid-fragment
type Ticket:
    subject: String where len_between(1, 80) and not_blank
    note: String where not_blank
```

- It works on a record's field, a table's column and a parameter.
- A blank value is refused wherever it comes from: your code, a form, a JSON body, a model's answer, an assistant's call.
- A form's field tells the browser too, so a person is stopped before sending.
- `not_blank and len_between(1, 80)` is the same rule the other way round.

Not yet: joining any other two rules with `and` (use a calc for a rule of your own), and native builds, which refuse a program that uses `not_blank` and say so.

If you wrote your own calc named `not_blank`, as the book showed until now, rename it: the built-in takes that name and takes no `else` message.
