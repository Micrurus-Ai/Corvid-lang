# A form brought back for an action's parameters draws their rules

When a browser's form to an action that takes one field per parameter is refused, the form comes back with each control drawn holding the rule written on its parameter, as a record's field with the same rule is drawn. It was drawn from the parameter's type alone.

```corvid-fragment
action print_copies(copies: Int where between(1, 9), note: String where not_blank) -> String requires anyone:
    return note + " x" + copies.to_string()
```

Posted `copies=30&note=++` from a browser, the page that comes back draws `copies` as a number control with `min="1"` and `max="9"`, and `note` as a `required` field that refuses text that is only white space. Before, `copies` had no `min` and `max` and `note` was not `required`, so the browser let the same mistake be sent a second time.

What to know:

- **The controls are the ones a record's fields get.** The same rules on the fields of a record that an action takes whole draw the same controls, from the same function.
- **The rule drawn is the rule checked.** Each server draws a parameter's control from the rule it reads the parameter holding: `corvid serve` from the action's own parameters, a built server from its route table.
- **The server still checks every value.** What the browser checks saves a round trip; it decides nothing.
- **The same on `corvid serve` and a built server.**
