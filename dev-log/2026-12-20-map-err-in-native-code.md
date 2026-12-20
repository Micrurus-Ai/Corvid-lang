# `map_err` in native code

`result.map_err(f)` ran on the interpreter only. It was the last method on the backend roadmap's list of methods that native code refused, so a built program that turned one error into another was turned away.

**What.**

- `map_err` is written out as the `match` it is: `Ok(value) -> Ok(value)`, `Err(error) -> Err(f(error))`. It is built where the list methods that take a function are written out as loops (`list_transform_loop`), and the lift step (`outage_lift`) makes it a function the compiler adds to the program. So the ownership analysis, the failure expansion and the lowering treat it as any function, with no second rule for what it retains or releases.
- A lambda's parameter is bound by the `Err` pattern itself and its body is the arm's, so no call is made. The locals it reads from around it are passed in under their own names. Any other function value is called through the value passed.
- The build check reads the lifted program, so it admits `map_err` with no rule of its own.
- Three build-check tests used `map_err` as their example of a refused method. They now use `confidence()` on a prompt's answer, which native code does not lay out yet. One of them still names a record as declared (`Note`).

No answer under `corvid serve` changes. The interpreter is unchanged. The roadmap item "Native code runs no number method, no `Option` question and no `range`" is ticked: every method it named runs on both engines.

**Tested.**

- New `parity/map_err.rs`, run on both engines with the leak count:
  - an `Ok` passing through and an `Err` mapped to its length, read back with `unwrap_or`, `is_err` and a `match`;
  - a lambda that reads a name from around it, on a result made by `ok_or`;
  - a named `calc` passed as the value, on an `Ok` and an `Err`.
  It failed before the change (the build refused `map_err`) and passes after.
- `cargo test -p corvid-driver --lib` (293) passes.
- Passed: the crates' tests and the parity suite, listed in the pull request.

**Not tested.** A `map_err` whose function can fail, such as one that calls a tool. The lift step handles that body as it does a list method's, but no test here holds it.
