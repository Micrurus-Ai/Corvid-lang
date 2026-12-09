# 2026-12-09: arithmetic in a WebAssembly build is checked

```corvid
agent total(price: Int, quantity: Int) -> Int:
    return price * quantity
```

Built with `corvid build --target=wasm`, this used to wrap around when the product did not fit in an `Int`. It now stops with a trap, as `corvid run` and a native binary do. Where the build carries source locations the trap names the line and says "integer overflow".

Also in a WebAssembly build now:

- `x != 0 and 10 / x > 1` does not divide when `x` is 0. `or` skips its right side the same way.
- `a == b` on two strings compares their text.
- `count + 0.5` with an `Int` and a `Float` works and is a `Float`.

`@wrapping` still wraps, on purpose.
