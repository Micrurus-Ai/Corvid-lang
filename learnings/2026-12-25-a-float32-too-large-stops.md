# A `Float` too large for a `Float32` stops

`Tensor.float32(values, shape)` now stops the run when a value is past the largest `Float32`, on `corvid run`, `corvid test`, `corvid serve` and in a program built with `corvid build`:

```corvid
agent main() -> Tensor<Float32, [n]>:
    big = 1e39
    return Tensor.float32([1.0, big], [2])
```

stops with ``Float overflow: `1e39` does not fit in a Float32 (the largest is 3.4028235e38)``. Before, that element became an infinity.

A value within the range converts to the nearest `Float32` (`3.0e38` converts). A value too small for a `Float32` rounds to the nearest one, or to `0.0` (`1e-50` becomes `0.0`), as in other languages and as `Float` arithmetic that underflows does.

So a `Float32` Corvid holds is always a finite number, as a `Float` is. The same rule holds where a `Float` becomes a `Float32` anywhere else: `T.from_json` of a `Float32` tensor field, a tensor read back from a trace, an embedding service's reply, and a model's `Float64` output read as `Float32`, through one function (`corvid_models::float32_of`).
