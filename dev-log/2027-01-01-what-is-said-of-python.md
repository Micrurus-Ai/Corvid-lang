# What is said of Python

Found by the AI testers of the fourth round (readiness 1231 and 1239).

- `corvid check --native` passed a program that imports Python with no `[python]` line, and the build refused it for that. The check asks the question the build asks (`undeclared_python`) and prints its words.
- What a Python function returns goes to Corvid as JSON, and two of the refusals were JSON's own. They are said as what the function returned.

**Left of 1231:** an `int` where a `Decimal` is declared is told to write a string, a whole number between Corvid's range and the largest float is shown rounded, and a `Result`'s value is "at `ok`". Those are the one decoder's words for every source of JSON.

**Tested.** On Linux: a program with the line missing and then written; the three values, each in one sentence with none of Python's lines; the other faults of a Python function; which engine `corvid run` says it uses. **Not tested:** Windows and macOS, and the full suite, which CI runs.
