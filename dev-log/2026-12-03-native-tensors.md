### Native builds hold tensors (native local models NL-1)

Native code refused every `Tensor`, so any program that built one ran on the interpreter. Now a native build holds tensors. Model calls are still interpreter-only; they come next (NL-2). [Proposal](../docs/proposals/native-local-models.md).

**Now:**
- **One set of rules.** The constructors' rules moved out of the interpreter into `TensorValue::build`, `items()` and `sizes()` in `corvid-models`: how list items become elements, the `Int32` range refusal, negative sizes and count against shape. The interpreter and the native runtime both call them, so the messages are identical.
- **A runtime-owned object.** A native tensor is a refcounted `corvid_typeinfo_Tensor` object whose payload points to an `Arc<TensorValue>`. It is dropped on final release or collector sweep, as a secret is. The runtime exports `corvid_tensor_new`, `_shape`, `_to_list`, `_eq` and `_display`. A broken rule stops the program with `corvid: runtime error: <the interpreter's message>`.
- **Code generation** treats a tensor as a refcounted pointer: ownership, assignment, list and record slots, typeinfo, an `EqualityLayout::Tensor` the structural walker compares through the runtime, the native JSON reader and writer, and a `Tensor` form in the decode plan that keeps the element and the shape as written. Two tensors of one element compare whatever their written shapes. A returned tensor prints as `Tensor<Int64, [2]> [9007199254740993, 2]`, the interpreter's form. A tensor as a command-line argument is refused by name, as on the interpreter.
- `native_ability` counts the constructors, `shape()` and `to_list()` as native.

**Decisions:** the alternatives (slot-map handles, element data in compiled memory) are weighed in the proposal. The refcounted object was chosen because a tensor kept in a list or record is freed like any other value, and no tensor rule is implemented twice.

**Proof:** four parity tests in `tests/parity/tensors.rs` cover answers, the printed form, the JSON form, tensors in lists and records with the leak detector, and three refusals that stop both tiers with one message. Also the interpreter's 299 tests, the new `a_tensor_is_built_by_the_constructors_rules` unit test, the codegen library tests (62) and the driver's native-ability tests (44).

**Found while here:** the decode plan had no tensor form, so the plan-driven JSON walkers, which already handled tensors, could never reach one from native code. Native `List<Float>.length()` is still not native; that is unrelated and already on the roadmap.
