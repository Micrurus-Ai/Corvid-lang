# Every unsafe block in four more runtime files says why it is safe

## What changed

Four more files in `crates/corvid-runtime/src/ffi_bridge/` deny `clippy::undocumented_unsafe_blocks` in their own source, and every `unsafe` block in them says what it relies on:

| File | Blocks |
|---|---|
| `tensor_object.rs` | 22 |
| `model_exports.rs` | 19 |
| `parallel_run.rs` | 20 (4 in its tests) |
| `secret_object.rs` | 18 |

Safety sections were added or made exact:
- `tensor_of` and `secret_of` now also require the object to stay live while the reference they return is used. Their signature lets the reference outlive it.
- `run_tokenizer`, `run_model` and `cached_group_plan` (all private) gained sections. `cached_group_plan` must be given a plan that stays at its address for the rest of the program, because its cache is keyed by that address.

Task codes were removed from these files' comments.

## Found on the way

- **One stream can be read by two parallel arms (readiness item 804).** The checker accepts a stream passed to two arms, and both engines print the same result: the arms split the stream's items. Native arms take turns on one thread, switching at each wait. Each arm shares the parent's locals rather than copying them. Reading a stream's next item takes `&mut` of it across the wait for a chunk. So with a stream that waits, two arms can hold that borrow at once, which is unsound. `parallel for` shares the same way. It is being fixed in the native runtime, where a second reader will wait its turn as it does on the interpreter.
- **A parallel loop's empty environment:** `corvid_parallel_for` builds a slice from `env` even when its length is 0, which needs a pointer that is not null. It is sound because code generation always passes a stack slot. The note says so.
- **A payload left unset until its box is written:** a tensor's or secret's payload stays unset between its allocation and the write of its box pointer, because their type info does not ask the allocator to zero it. No path where a collection runs inside that window was found, but none was ruled out either. Filed as readiness item 806.

## Tested

- `cargo clippy --locked -p corvid-runtime --lib --tests -- -A clippy::all` passes. Removing one safety note from each file made it fail.
- `cargo test -p corvid-runtime --lib`: 1339 passed.
- The two-arms program was checked with `corvid check` and run on both engines (`corvid run --target interp` and `--target native`). Both printed 3.

## Not tested

- Nothing runs differently: only comments, docs, lint attributes and task codes changed.
- The two-arms program with a stream that waits for each item. That is where the aliased borrow would show.
