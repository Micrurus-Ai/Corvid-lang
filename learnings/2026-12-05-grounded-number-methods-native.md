# 2026-12-05: methods on a grounded number in a native binary

`corvid build` now compiles a built-in method called on a grounded number or boolean, and the result keeps the number's sources:

```corvid
count = count_in(report)          # Grounded<Int>
label = count.to_string()         # Grounded<String>, still naming the report
```

Before, `corvid build` refused this by name and the program ran on the interpreter only.

Still on the interpreter only: a grounded number inside another value (a record field, a list item, an `Option`), and a grounded number as a tool parameter, an `approve` argument or the subject of a `match`.
