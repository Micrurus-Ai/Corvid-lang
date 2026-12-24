# A `Float` remainder is the same on both engines

**What was wrong.** `%` on two `Float`s gave different answers on the two engines for finite numbers. Cranelift has no remainder instruction, so native code computed `a - trunc(a / b) * b`, which rounds the quotient before truncating it. The interpreter uses Rust's `%`, the exact remainder (C's `fmod`). Found while writing the proposal for readiness item 317 ([proposal](../docs/proposals/float-arithmetic-stops-on-nan-or-infinity.md), slice 0). The test, run before the fix, printed:

| | `1e17 % 3.0` | `-0.0 % 1.0` | `1e308 % 1e-10` |
| --- | --- | --- | --- |
| interpreter | `1.0` | `-0.0` | `0.00000000008242447678659312` |
| built program | `0.0` | `0.0` | `-inf` |

**The change.** `corvid_runtime::number_methods::float_rem` is the one remainder. The interpreter's `float_arith` calls it, and a built program calls it through the new export `corvid_float_rem`, as `pow` already goes through `corvid_float_pow`.

**Alternatives.**
- Emitting an exact remainder in Cranelift instructions means writing `fmod` by hand: a loop of scaled subtractions, which would be a second copy of the rule to keep equal to Rust's.
- Calling the C library's `fmod` directly is the same answer, but it would be a second function beside the one the interpreter calls.

The call costs a function call where four instructions were; `%` on a `Float` is rare in hot loops, and the instructions were wrong.

**Tested.** `parity/float.rs::float_remainder_is_exact_on_both_tiers` runs `1e17 % 3.0`, negative operands on each side, `5.5 % 2.5`, `-0.0 % 1.0` and `1e308 % 1e-10` on the interpreter and as a built binary and compares the text. It failed before the fix with the table above, and passes after. The rest of `parity/float.rs` passes. `cargo check -p corvid-cli` passes.

**Not tested here.** The full parity suite and the other targets (`cdylib`, server) are left to CI; they lower `%` through the same `lower_binop_strict`.
