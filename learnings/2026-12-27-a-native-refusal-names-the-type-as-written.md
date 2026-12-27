# A native refusal names a type as you wrote it

When `corvid build` refuses something it cannot build as native code yet, the message names a `Response`, `Conflict` or `Ranked` type with its arguments, as your source writes it:

```corvid
agent main() -> Int:
    seen: Map<Response<String>, Int> = {}
    return 1
```

```text
a `Map<Response<String>, Int>` has `Response<String>` keys, and a built program's map keys are `String`, `Int`, ...
```

Before, the same message said `Map<Response, Int>` and `Response` keys, which did not say which response type was meant in a program with several. A type nested in another is named the same way: `List<Ranked<Response<String>>>`.
