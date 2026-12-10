# 2026-12-10: the compiler runs your calcs on constants

When a `calc` is called with constants, the compiler works out what happens. If the call can never succeed, that is a compile error:

```corvid
calc share(total: Int, people: Int) -> Int:
    return total / people

agent demo() -> Int:
    return share(100, 0)
```

```text
[E0269] `share(100, 0)` can never succeed: division by zero
    it stops at line 2: `return total / people`
```

The same goes for a record or an argument that breaks its `where` refinement through a calc, such as `Order(make_sku(5))` when `sku` must be ten characters.

There is nothing to write to ask for this. It applies to expressions made only of constants and calls to calcs; a call with a value known only when the program runs is checked then, as before.

A calc that takes very long is not evaluated while compiling. The compiler says so with a note (`W0213`) and the program still compiles and runs.
