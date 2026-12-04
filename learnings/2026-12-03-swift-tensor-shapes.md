# 2026-12-03: the Swift SDK refuses a tensor of the wrong shape

A tensor in the generated Swift SDK now carries its declared shape in its type, as in `CorvidTensor<CorvidFloat32, CorvidShape_batch_x_8>`. Decoding refuses three things, with the same messages the Python and Kotlin SDKs give:
- a shape that does not match the declared fixed sizes;
- a data count that does not match the shape;
- `Int64` text that is not an exact in-range integer.

A named size such as `batch` accepts any size. Code that names `CorvidTensor<CorvidFloat32>` with one type argument must add the shape type that the generated model declares.
