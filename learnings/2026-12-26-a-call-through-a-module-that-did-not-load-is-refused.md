# A module is checked against the packages the program loads

A program's packages are found through the program's `Corvid.lock`, for every file the program imports. A module in a folder that has a `Corvid.lock` of its own (a folder that is also a project) is checked against the package the program's lock pins, the one the program runs:

```corvid
# main.cor, beside the program's Corvid.lock
import "./lib/helpers" as h

agent main() -> Int:
    return h.scale(2)
```

```corvid
# lib/helpers.cor, beside a Corvid.lock of its own
import "corvid://@scope/greet/v1.0.0" as g

public agent scale(x: Int) -> Int:
    return g.hello() * x
```

Before, `helpers.cor` was checked through `lib/Corvid.lock`. If that lock did not lock the package, `corvid check` passed with `g.hello()` typed as unknown, and `corvid run` failed. Now the program checks and runs, on the interpreter and as a built program.

A module whose import cannot load is one compile error that says which import and why (for example, a package no lock has), for `corvid check`, `corvid run` and `corvid build` alike. A call through its alias is never passed as an unknown type.
