# A limit of nothing is not shown to a reviewer

Three wordings that misled: part of readiness item 1189, and two of the three in 861.

## Decisions

- **A cost limit of zero is left out of the approvals page.** An AI tester read "cost limit: $0.0" beside a refund as "this is free". Saying what the limit covers was the other way, but authors use it for both: what an action spends to run, and the amount it moves. So the words stay and the zero goes.
- **`-> pass` in a match arm is an error of its own,** read as `-> nothing`, so nothing else follows from it. It shares `E0058` with `-> return x`: both are a statement where an arm gives a value.
- **A `Decimal`'s method on a `Float` says how to write the money.** Only for a method `Decimal` has and `Float` has not.

## Left open

1189: the page does not name a call's values, since the approval keeps none of their names. 861: the delegation endpoints' own sentence for a body that is not JSON.

## Tested

On Linux (WSL): the parser (300), the checker (843), the runtime's approval tests (85), the error reference and the check of what messages say. The old wordings were seen on the build before.

## Not tested

The approvals page in a browser. Its text is held by the page's own tests, for both servers draw it with one function.
