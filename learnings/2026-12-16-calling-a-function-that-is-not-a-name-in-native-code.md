# A built binary calls a function read from a list or returned by a call

2026-12-16

A built binary could call a function value only through a name. It now calls one wherever it is read:

```corvid
calc double(n: Int) -> Int:
    return n * 2

calc make(mark: String) -> (String) -> String:
    return text -> text + mark

agent main() -> String:
    steps = [double]
    return make("!")("a") + steps[0](2).to_string()
```

This answers `a!4` under `corvid run` and as a built binary. The interpreter always ran it.

A record's field that holds a function is still read into a name before it is called, on the interpreter and in a built binary alike: `render = page.render`, then `render(x)`.
