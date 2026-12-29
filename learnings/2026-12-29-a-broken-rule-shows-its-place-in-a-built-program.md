# A broken rule shows its place in a built program

When a built program stops because a value breaks a rule (`between`, `len_between`, `not_blank`, `at_most_places`, or a `calc` of your own), it now shows where, as `corvid run` does:

```
error: `Order.qty`: Write a number between 1 and 10 (this value is 40, which `between(1, 10)` refuses)
 --> src/main.cor:6:9
  |
6 |     o = Order(n)
  |         ^^^^^^^^
```

This holds in an imported module too. A type declared in a module now always runs its own module's rule; before, the interpreter could run a different calc of the same number from the root file.
