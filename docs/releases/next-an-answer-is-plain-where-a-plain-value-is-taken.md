# An answer is plain where a plain value is taken

## Fixed

- **A rule asked with `Type.field.check` is applied to an answer that has a source or a confidence.** A blank text passed `not_blank`. If your program checks a model's answer so, look at what it let through.
- **Such an answer can be a bound of `range`, the text of `from_json`, a record's or a case's field, a function value's argument, or added to a map's item.** The program stopped with "expected `Int`, got `Grounded<Int>`", there or where the value was next used.

## What stopped compiling

An `@grounded_pure` agent that gives a sourced value to one of these places, where the source ends. An agent that loses a confidence in one, a `range` bound left out, before a step that asks a person below a confidence.
