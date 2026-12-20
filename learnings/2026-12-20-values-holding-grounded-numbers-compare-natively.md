# Values holding grounded numbers compare in a built program

A list, a record or an `Option` that holds grounded numbers can be compared with `==` and `!=`, and a list of them can be asked `contains` and sliced, in a program built with `corvid build` as on the interpreter:

```corvid
counts = [grounded_echo("red").length(), grounded_echo("blue").length()]
has = counts.contains(grounded_echo("tan").length())   # true: 3 == 3
```

Two grounded numbers are equal when their numbers are, whatever their sources. `reverse`, `sort`, `join` and `map` on a list of grounded numbers still run on the interpreter only, and a build says so by name.
