# Number methods in native code

`min` and `max` on an `Int`, and `abs`, `min`, `max` and `pow` on a `Float`, ran on the interpreter only. `corvid build` refused a program that used any of them by name ("program calls `max` on `Int`, which native code does not run yet"). Found while looking for a method native code still refuses: these, `abs` and `pow` on an `Int`, `sqrt`, `parse_float`, the `Option` questions and `range` were all refused.

**What.**

- `corvid_runtime::number_methods` (new) is what `min`, `max` and `pow` give on two `Float`s: Rust's `f64::min`, `f64::max` and `powf`. `min` and `max` answer the other number when one is NaN, which a machine instruction would not, so they are calls, not instructions.
- `corvid_float_min`, `corvid_float_max` and `corvid_float_pow` (new exports) call them for a built program, and the interpreter's `FloatMin`, `FloatMax` and `FloatPow` arms call them too (a change in the other session's area, made with its agreement), so there is one copy.
- `min` and `max` on an `Int` are `smin` and `smax`, and `abs` on a `Float` is `fabs`, the same answer as the interpreter's `i64::min`, `i64::max` and `f64::abs` on every value.
- `corvid_codegen_cl::native_number_method` names the methods native code runs; the lowering and the build check both ask it.

**Decided.** Only the methods that cannot fail are in this slice. `abs` and `pow` on an `Int` stop on overflow, `pow` stops on a negative exponent and `sqrt` on a negative number, each with a sentence that carries the values. How a built program and a library say those sentences is a design question, and gets a proposal before it is built.

**Tested.**

- New `parity/number_methods.rs` runs each program on both engines. It covers whole-number `min` and `max` with a negative, and every decimal answer written out: a root by `pow`, a fractional power, a negative's `abs`, `-0.0`'s `abs`, the `min` of the two zeros, and a power too large to hold (`inf`). It failed before the change (the build refused `max`) and passes after.
- Passed: the crates' tests and the parity suite, listed in the pull request.

**Not tested.** A NaN reaching `min` or `max`: both engines stop on `0.0 / 0.0`, and no program here makes one another way.
