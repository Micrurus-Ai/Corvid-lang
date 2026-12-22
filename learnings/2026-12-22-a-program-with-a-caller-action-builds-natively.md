# A program with an action that takes a caller builds as native code

`corvid build` used to refuse any program that declared an action taking a `Caller`. Now such a program builds when it starts from `main`. The action still checks its caller against its `requires` on entry, in native code as in the interpreter.

Two cases are still refused, by name. A `main` that takes a `Caller` is refused, because a command line cannot carry one: serve the program instead, or reach the action from a route. A library build is refused too, because the program that loads a library could pass in any caller it likes.
