# 2026-12-05: a grounded number keeps its own sources in a native binary

A `Grounded<Int>`, `Grounded<Float>` or `Grounded<Bool>` in a program built with `corvid build` now carries its own sources, as it does with `corvid run`:

```corvid
first = count_in(report_a)        # sources: report a
second = count_in(report_b)       # sources: report b
total = first + second            # sources: report a, then report b
if total > 10:                    # a grounded Bool decides the branch
    return first                  # still report a's sources, not b's
```

Before, a native binary remembered only the sources of the grounded number made last, so `first` could leave a library naming report b. A library function that returns a grounded number now gives its host that number's own sources.

A native program that holds a grounded record or list, such as a prompt's `Grounded<Decision>`, now frees it. Before, it was kept until the program ended.

What still runs on the interpreter only, each refused by `corvid build` with its name:

- a built-in method on a grounded number, such as `count.to_string()`;
- a grounded number inside another value: a record field, a list item, an `Option` or a `Result`;
- a grounded number as a tool parameter, an `approve` argument or the subject of a `match`;
- comparing two grounded records or lists with `==`.

Inside a `match` arm or a lambda, bind a grounded value to a name before using it in an operator if `corvid build` asks you to.
