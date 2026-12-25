# A function value stops only its row

When an item that `show_each` draws carries a function as a value, and the calc calls it, a stop inside that function now marks only its row in native code too:

```corvid
type Line:
    n: Int
    shown: (Int) -> Int

calc line_row(line: Line) -> View:
    f = line.shown
    return ui.inline_text(f(line.n).to_string())
```

`[Line(5, portion), Line(0, portion), Line(4, portion)].show_each(line_row)` answers the page with row 2 marked "This row could not be shown." on a built program, as on `corvid run`. The same holds for a lambda in place of `portion`. Before, a built program stopped the whole run.
