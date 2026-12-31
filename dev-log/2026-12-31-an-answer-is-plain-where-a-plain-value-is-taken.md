# An answer is plain where a plain value is taken

## What it is

A value can carry a source (`Grounded`) or a confidence, as a model's answer does. Given to a place that takes a plain value, both end there, and the checker records the step so that lowering takes them off. A review of #1289 found one place that did not record it, `range(0, answer)`, and a review of #1495 another, a rule asked with `check`. About thirty small programs were then run, one for each place and kind of value. These did not record it:

- a bound of `range`;
- the value a rule is asked of, `Slot.name.check(answer)`;
- the text `from_json` reads;
- a field of a record literal, with a value, with its name alone, or over a spread;
- a field of a case of a `choice`;
- an argument to a function value, and what a lambda answers;
- what is added to a map's item, `m[k] += answer`.

The plain place met the wrapped value. A `range` and a `from_json` stopped with "expected `Int`, got `Grounded<Int>`"; a wrapped field or item did so later, where it was used. A rule was not applied: a blank text with a source passed `not_blank`.

## Decisions

- **Each place records the step with the one function the others use,** so both engines take the value out where it is written, and an `@grounded_pure` agent is refused it, as for a tool's argument.
- **A bound of a `range` is read as a condition is:** it says how many times to go round. An agent with a step that asks a person below a confidence is not refused for it.
- **A field written by its name alone is lowered as any expression is.** It was built apart, and would have missed the step.

## What it changes for a program that compiles today

An `@grounded_pure` agent that gives a sourced value to one of these places is refused, and so is an agent that loses a confidence in one before a step that needs it. Each lost it without a word before.

## Tested

- `a_sourced_value_where_a_plain_one_is_taken`: one program of 21 uses, for a value with a source and for one with a confidence, run by the interpreter and as a built program. It passes on both. On the code before this change the interpreter stops at the first of them, "expected `String`, got `Grounded<String>`", so the test shows that failure and not each of the others; those were seen one by one by hand, on the interpreter, with an earlier build.
- The library tests of `corvid-types` (825) and `corvid-vm` (353), and the driver's tests of grounded indexes, method arguments, operands and tables.

## Not tested

A table's own calls, `take`, and the methods of times and durations with such a value.
