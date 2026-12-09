# 2026-12-09: four programs that ran on the interpreter and broke when compiled

All four now behave the same under `corvid run`, `corvid build` and the interpreter.

```corvid
agent add(numbers: List<Int>, n: Int) -> Nothing:
    numbers.append(n)
```

A `-> Nothing` agent that ends without `return` used to crash the compiled binary with no message.

```corvid
return match input:
    Err(reason) -> echo(reason)
    _ -> echo("ok")
```

Passing what a `match` arm bound to another agent used to stop the compiled binary with "corvid_release on already-freed allocation".

```corvid
numbers = [] + result.numbers
```

An empty list beside a list used to fail the native build with "encountered `Unknown` type at codegen". The empty list now takes the other list's type.

```corvid
return match value:
    Err(scale) -> scale * 2.0
    Ok(count) -> (count + offset) * 0.5
```

`Float` arithmetic in a `match` arm used to run on the interpreter only. It now compiles.
