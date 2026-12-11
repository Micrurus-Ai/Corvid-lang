# 2026-12-11: a form takes money and a time

A record with a `Decimal` or an `Instant` field has a form. Declare the field with its real type and read it as that type:

```corvid-fragment
type Payment:
    what: String
    amount: Decimal
    due: Instant

server pay:
    route GET "/" -> html:
        return form_for("POST /pay", "Pay")

    route POST "/pay" form Payment -> html:
        return body.what + " costs " + body.amount.to_string()
```

- `amount` is a text control with a numeric keypad on a phone. What is typed is what arrives: `12.50` stays `12.50`.
- `due` is written with its offset, such as `2026-01-31T09:30:00Z`. The form does not guess a time zone. A date and time picker is planned.
- Text that is not a number or a time is refused with status 400 and the field named, before your code runs. You no longer take a `String` and call `parse_decimal()` yourself.

Other exact-text types (`Duration`, `ZonedTime`, `Currency`) are still refused by name in a form.
