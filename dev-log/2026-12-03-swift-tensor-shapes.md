### The Swift SDK checks a tensor's shape

The Swift SDK checked only a tensor's element. A `CorvidTensor` with the wrong shape, a count that did not match its shape, or `Int64` text out of range decoded without complaint, while the Python and Kotlin SDKs refused it. Now Swift refuses it too.

**Now:**
- **Each shape is a type.** `Tensor<Float32, [batch, 8]>` becomes `CorvidTensor<CorvidFloat32, CorvidShape_batch_x_8>`. The shape type carries its sizes, with `nil` for a named one that any size meets, and its declared text for error messages. The decoder refuses a shape that does not match the declared sizes, a count other than the shape's product (checked for overflow), and `Int64` data that is not exact decimal text in range. The messages match Kotlin's: "expected a shape [batch, 8]", "expected 2 elements", "an Int64 as decimal text".
- **One list of shapes.** `tensor_shapes` walks the same typed places as `mentions_tensor`, so each shape the contract uses is declared exactly once. `TypeName::shape_text` gives a shape its canonical spelling, whatever the contract's spacing.

**Decisions:** two ways to carry the sizes were considered: a shape type parameter, or a per-field check in each record's `init(from:)`. The type parameter won because it also covers a tensor inside a list, an option, a sum-type variant or a `Ranked`, without code generated for each place. A shape's type name keeps the names as written, so `[batch, 8]` reads as itself. An underscore inside a name is doubled and sizes are joined with `_x_`, so two different shapes never share a type.

**Proof:**
- `swift_models_round_trip_tensors_and_an_outputs_record` compiles the generated SDK with `swiftc` and checks each refusal: a wrong element, a wrong fixed size, a wrong rank, a wrong count, an `Int64` out of range and `+7`;
- `a_tensor_shape_names_its_own_type` checks the naming and that two shapes never collide.

**Found while here:** the "type-name parser splits `Tensor<Float32, [batch, 8]>` at the comma" item that was handed over had already been fixed on 2026-11-29. Its parent roadmap item stayed open only because of this Swift gap, and it is now closed.
