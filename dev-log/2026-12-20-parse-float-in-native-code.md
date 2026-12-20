# Reading a decimal number from text, in native code

`"2.5".parse_float()` ran on the interpreter only, and a build refused it by name. A program that reads a number from a form, a file or a model's answer reaches for it early.

**What.**

- `corvid_runtime::string::parse_float` is added beside `parse_int`: the trimmed text read as Rust reads an `f64`, or the error `not a number: `<text>``.
- `corvid_string_parse_float` (a new export) fills a `Result<Float, String>` the way `corvid_string_parse_int` fills a `Result<Int, String>`, and the lowering arm for `parse_int` now serves both.
- **Made stronger.** The interpreter's `parse_int` arm carried its own copy of the reading rule. Native code already called `corvid_runtime::string::parse_int`, so the two could drift: a change to what counts as a number on one engine would not reach the other. Both interpreter arms now call the shared pair. The answers and sentences are unchanged. This is in the other session's area, and I asked that session first.

No answer under `corvid serve` changes.

**Tested.**

- New `parity/reading_numbers.rs`, run on both engines:
  - eleven texts read as a `Float` and written back digit for digit. The reader accepts each of them: ` 2.5 `, `1e3`, a trimmed `-1e3`, `.5`, `7`, `1.`, `inf`, `-inf`, `-0.0`, `0.1` and `nan` (written `NaN` on both engines). So the shared function decides what a `Float` text is, as the other session asked;
  - the error sentence for `2,5`, and `Err` for an empty text and for `abc`;
  - `parse_int`'s sentence and a trimmed integer, read through the same module.
  It failed before the change (the build refused `parse_float`) and passes after.
- Passed: the crates' tests and the parity suite, listed in the pull request.

**Not tested.** Arithmetic on a NaN read from text. Both engines read it; what arithmetic does with it is outside this change.
