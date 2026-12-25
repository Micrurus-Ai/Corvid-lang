# A built server marks a row it cannot show

`show_each` now runs in native code, so a built server (`corvid build --target=server`) and a built program draw a list one row at a time exactly as `corvid serve` and `corvid run` do.

```corvid
calc amount_row(text: String) -> List<View>:
    amount = text.parse_decimal().unwrap_or(0)
    return [ui.inline_text(text), ui.inline_text(amount.format_currency("USD", "en-US"))]

agent page() -> String:
    rows = ["1.50", "1.005", "2.25"].show_each(amount_row)
    return ui.page("Amounts", [ui.table("Amounts", ["Written", "Shown"], rows)])
```

On both servers the page is answered `200`. The second row is replaced by "This row could not be shown.", the run's trace has the same `row_not_shown` event with the row's place and why it stopped, and the log has the same line:

```text
corvid: row 2 of 3 could not be shown by `amount_row`: arithmetic error: 1.005 has more digits after the point than USD shows (2); ...
```

A built server no longer refuses a program that calls `show_each`.

The same calc called anywhere other than `show_each` still stops the program when it fails, with the same message as before.

A row whose calc nests calls more than 10,000 deep is not marked: the limit is not the row's fault, so the whole run stops, in native code as on the interpreter.
