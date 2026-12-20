# The questions an Option answers, in native code

`opt.is_some()`, `opt.is_none()` and `opt.ok_or(e)` ran on the interpreter only. A build refused any program that asked one ("program calls `is_none` on `Option<Int>`, which native code does not run yet"), and these are among the first methods a program reaches for.

**What.**

- `is_some` and `is_none` test the pointer. Every native layout of an `Option` uses null for `None`: a counted payload is the value itself, any other payload is a box. So neither question needs to know the layout. The option is released after the test unless it was a name, which is read without a reference of its own.
- `ok_or` is `unwrap_or`'s choice with the answer wrapped. It is lowered in the same function (`unwrap_or.rs`): the payload goes into an `Ok`, the argument into an `Err`, and ownership is handled as `unwrap_or` handles it. The argument is evaluated first, whatever the option holds, as the interpreter evaluates a method's arguments.
- `native_option_question` and `native_ok_or` (in `corvid-codegen-cl`) are the one rule the lowering and the build check ask. `ok_or` is admitted when the option and the `Result` it answers are values native code holds. None of the three can fail, so a library has nothing to hold.
- Three build-check tests used `is_some` or `is_none` as their example of a method native code refuses. They now use `map_err`, which is still refused.

No answer under `corvid serve` changes. The interpreter is unchanged.

**Tested.**

- New `parity/option_questions.rs`, run on both engines with the leak count:
  - `is_some` and `is_none` on an option held as a name and on one made on the spot, present and absent, of an `Int`, a `String`, a record and a `Float`;
  - a name asked twice, still there to use;
  - `ok_or` with payloads and errors of each kind, read back with `is_ok`, `is_err`, `unwrap_or` and a `match`.
  Each failed before the change (the build refused the method) and passes after.
- `cargo test -p corvid-driver --lib native_ability` passes.
- Passed: the crates' tests and the parity suite, listed in the pull request.

**Not tested.** `ok_or` on a `Grounded<Option<T>>`: a grounded option is a different receiver and is still refused by name.
