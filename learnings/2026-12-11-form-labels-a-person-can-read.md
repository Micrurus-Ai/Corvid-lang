# 2026-12-11: forms read better and check sooner

A form made by `form_for` now does two things with what the record already says:

```corvid-fragment
type Trip:
    traveller_name: String where len_between(2, 40)
    seats: Int where between(1, 6)
    note_to_driver: String
```

- **Labels read as words.** The three controls are labelled "Traveller name", "Seats" and "Note to driver".
- **A field's rule reaches the browser.** `traveller_name` is required and needs at least 2 characters; `seats` accepts 1 to 6. The browser stops a wrong value before it is sent.
- A text field with no rule, like `note_to_driver`, may be left empty.
- The server checks every value again. A text field's greatest length is checked only by the server.

You write nothing new: declare the rule on the field once.
