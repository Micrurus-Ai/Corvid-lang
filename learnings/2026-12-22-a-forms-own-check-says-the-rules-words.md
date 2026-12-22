# A form's own check says the rule's words

A form drawn by `form_for` still lets the browser refuse a value before it is sent, using the `min`, `max`, `minlength`, `required` and `pattern` it draws from a field's rule. The browser now says the sentence the server would answer for the same text, not its own words. With `seats: Int where between(1, 99)`, typing `100` shows "Write a number between 1 and 99.", a blank `seats` shows "Write a whole number.", and a rule with `else "Write the date as 2027-03-13."` shows those words. It is the control's validation message, the one the browser shows beside the field and a screen reader reads.

The forms script sets the message. Each control carries the sentences in `data-corvid-refused` (its rule's) and `data-corvid-unreadable` (for text that is not a value of its kind). With no script, the browser still refuses the value, in its own words, and the server checks every value again either way.

A form sent back after a refusal says the same sentences, and now loads the forms script, so it also fills the `corvid_csrf` field when it is sent again. This holds on `corvid serve` and on a built server.
