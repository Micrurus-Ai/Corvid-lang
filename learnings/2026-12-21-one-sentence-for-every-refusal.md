# A refused value is told one sentence, however it was sent

When a served application refuses a value, the entry for it in the `refused` list carries one whole sentence in `message` that says what to write. It is the same sentence whether the value came in a JSON body, a form, a query, a path or a flag of `corvid act`, and on `corvid serve` and a built server alike.

```corvid-fragment
type NewSignUp:
    name: String shown as "Your name" where len_between(1, 40) and not_blank
    date: String shown as "Which Saturday" where is_workshop_date else "Write the date as 2027-03-13."
    seats: Int where between(1, 6)
```

Sent `date` "tomorrow" and `seats` 0, as JSON or as a form:

```json
{
  "error": "invalid_body",
  "detail": "`date`: Write the date as 2027-03-13. (1 more value was refused.)",
  "refused": [
    { "path": "date", "in": "body", "label": "Which Saturday", "rule": "is_workshop_date", "message": "Write the date as 2027-03-13.", "found": "\"tomorrow\"", "value": "tomorrow", "missing": false },
    { "path": "seats", "in": "body", "label": "Seats", "rule": "between(1, 6)", "message": "Write a number between 1 and 6.", "found": "0", "value": 0, "missing": false }
  ]
}
```

(The keys beside the list that describe the first entry, `field`, `rule` and `message` here, are left out of the example. They are unchanged.)

What to know:

- **`message` stands on its own.** It names no field, shows no value, and has no code marks, no type's name and no `calc`'s name: `Write a whole number.`, `Write an amount such as 12.50.`, `Choose one of Starter, Main, Dessert.`, `Fill this in.` A page of your own shows `label` and `message`; Corvid's refused-form page shows the sentence alone under the field and `label: message` in the list at the top.
- **A rule of your own says your words and nothing else.** Write the `else`: without it a person is told `This value is not accepted.`, because only you know what the rule wants. The calc's name is in `rule`, for you.
- **`detail` is made from the list:** the first refused value's `path` in code marks, its sentence, and how many more were refused. It no longer names the declaring type (`NewSignUp.date`) or the calc.
- **`corvid act` prints one line per refused value:** ``error: `--date`: Write the date as 2027-03-13.``
- **Key on `rule`, `path`, `in` and `missing`, never on the words.** `message` and `detail` are for a person and may be reworded in any release. No key, `error` code or status changed here.

Every sentence, old beside new, is in [`docs/releases/next-what-a-refused-input-says.md`](../docs/releases/next-what-a-refused-input-says.md). The backend guide's [section on a refused body](../docs/guides/backend.md#json-bodies-and-replies) says what each key is.

Not changed: the error your own code gets when it builds a value that breaks a rule, and what `T.from_json` returns in a `JsonError`.
