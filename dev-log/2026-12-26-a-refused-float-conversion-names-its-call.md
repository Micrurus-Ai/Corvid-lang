# A refused Float conversion names its call, on both engines

Readiness item 338, found by Desktop with 333 (#1375). When `to_int_truncated()`, `floor()`, `ceil()` or `round()` got a `Float` past the `Int` range, both engines stopped with one sentence that named neither the call nor the number. A built program could not do better: its failure carried only a kind and a line.

## What changed

- **One sentence, with the call.** `corvid_runtime::number_methods::float_to_int_failure(method, value)` writes the call as the program wrote it, then the shared sentence: `` `1.0e300.round()`: a Float outside the Int range, or not a finite number, cannot become an Int ``. A negative value is written in parentheses, as `pow()`'s failure writes one. `FloatToInt` names the four methods and the number a built program passes for each.
- **A built program passes the call.** Code generation calls `corvid_float_to_int_failed(method, value, line, held)` with the value the method was called on, in place of arithmetic failure kind 4, the way a `Float` operation's failure already passes its operands. In a library the same sentence is held for the host.
- **The interpreter** builds its stop through the same function, given the method and the value.

## Tested

- `corvid-codegen-cl --test parity number_methods` (5): for each of the four methods, on `1e300`, `-1e300` and `2^63`, the interpreter's arithmetic error and the built program's stop carry the same sentence, naming the method. With both engines put back to the old sentence, the test fails on the interpreter's words.
- `corvid-runtime --test cdylib_catalog a_float_outside_int_range` (1): a library that holds the failure gives its host the sentence naming `round()` and the value.
- `corvid-runtime --lib` (1082, including the sentence and method-code tests), `corvid-vm`, `corvid-codegen-cl --lib`, `corvid-cli --test check_validates_imports` (22), `cargo check --workspace --all-targets`.

## Not tested

- A conversion inside an imported module, where the line is 0. The sentence is the same; only the line is left out, by the path every failure takes.
