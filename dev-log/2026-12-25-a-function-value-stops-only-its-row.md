# A function value stops only its row

Market-readiness item 326, found with 324 while building `show_each`'s native half (#1318).

## What was wrong

In native code, the functions compiled to hold their stops in a `show_each` row were those the row's calc reaches by a call or by naming them. A function that arrived inside the item as a value, and that the calc called, was not among them. A stop in its body ended the run on a built program where the interpreter marked the row. With `Line(0, portion)` or `Line(0, n -> 100 / n)` in row 2, the interpreter answered the page with row 2 marked, and native code stopped with `division by zero`.

## What changed

- `shown_rows::held_and_values` (used by `held_functions` and `function_values_held`): when a held function calls a function value (`ClosureLocal` or `ClosureValue`), the value may have been made anywhere in the program. So every function named as a value anywhere, and every agent a lambda's body was lifted into, is held too, and so is what they reach.
- `OutagePlan::as_function_value`: while the lifter decides whether to lift a lambda kept as a value (`Lifter::checked_lift_as_value`), the plan answers as holding when function values are held. A lambda whose body can stop is then lifted into an agent whose stops unwind. That agent is held through the lambda's checked call, and the closure's caller, a held function, tests for the stop after the call.
- A lambda written straight into `map`, `filter` and the like is unchanged. It is written into its loop, not kept as a value.

## Decided here

- **Hold every possible value, not refuse the calc.** The readiness item allowed refusing such a calc by name until values were held. Holding them is the stronger form, and it is small: the values are already found by the same walk over the program. Which value runs is not known at the call, so every one that could is held.
- **Outside a row, a value stops as before.** The runtime holds a stop only inside a row scope or a library call (`library_lock::holds_stops`). A held function value called anywhere else stops the program at once. Native code's text for a lambda's stop outside a row now carries ", at line N", as every held function's has since #1318, where before it trapped without a line.

## Tested

- `a_row_that_cannot_be_shown_is_marked_alike_on_both_engines.rs` has three new cases on both engines:
  - a named function used only as a value, carried in the item and stopping in row 2;
  - the same with a lambda;
  - the lambda called outside any row, which still stops both engines with exit 1.
  
  Without the change, the named case and the lambda case each failed ("the same page"). With it, all eight cases pass.
- The suites listed in the pull request.

## Not tested

- The cost of holding every function value in a program whose rows call one. It adds to readiness item 324 (measure the held tests' cost), which stays open.
- A function value that arrives through a parameter of the calc, or from a list of functions, rather than a record field. These take the same path: a `ClosureLocal` or `ClosureValue` call in a held function, and values found program-wide. But no test holds them.
