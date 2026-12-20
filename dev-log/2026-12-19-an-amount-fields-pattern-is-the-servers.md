# An amount field's pattern is the server's

Part of readiness item 234: "The form's own pattern refuses `+12.50`, which the server accepts."

## What was wrong

A generated form's `Decimal` field carried `pattern="-?[0-9]+(\.[0-9]+)?"`, written by hand in the form drawer. The `Decimal` parser also reads a leading `+`, and the schema a client reads already published the right pattern, `^[+-]?[0-9]+(\.[0-9]+)?$`. Two copies of one rule, and they had drifted: the browser refused text the server takes.

## What changed

`corvid_public_json::text_scalar::DECIMAL_PATTERN` is the one copy. The JSON Schema anchors it, and the form's field uses it as it is. The schema's published text is unchanged. Both servers draw forms through the same function, so both carry it.

The note in item 228 that the field "allows a minus sign" is left as it is: the server takes a negative `Decimal` unless the program's own rule refuses it, so the field matches the server.

## Tested

- `the_decimal_pattern_is_the_parsers_shape`: twenty texts, each matched by the pattern exactly when `Decimal::parse` reads it, `+12.50` among them. `the_schema_publishes_the_one_pattern` holds the schema's text.
- `a_form_takes_money_and_a_time` (3 passed), with the field's expected pattern changed to the new one.
- `native_forms`, the interpreter against a built binary: 5 passed.

## Not tested

- A browser: nobody typed `+12.50` into a drawn field. The pattern is standard HTML and the test holds the attribute's text.
- The tests were written with the change; the old pattern refusing `+12.50` is read from its text, not run.
