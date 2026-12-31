# Every guard that passes a failure on runs natively

Readiness item 798, the widening of a narrowing. Native code ran `?` in a `match` arm's guard by moving each such guard into its arm, and the arm copied every arm after it, those already moved included. So `n` guards made `2^n - 1` copies, and a `match` with more than four was refused by name. `corvid run` ran any number.

## What changed

Each arm `P if g -> b` whose guard passes a failure on becomes a choice, then a run:

```text
match (match name: P -> g; _ -> false):
    true -> (match name: P -> b)
    _ -> rest
```

The arms between two such guards stay one `match` of their own, which falls through to the next with `_`. Every arm is written once, so the size grows with the number of arms, not with two to the power of the guards.

- **The guard runs where it ran:** when `P` matches and no arm before it did.
- **It holds:** `b` runs. The run's `match` needs no way out: the choice has seen that `P` matches, and native code ends a `match` no arm takes with a trap anyway.
- **It does not hold:** the later arms are tried on the same value.
- **It fails:** the `?` stands in an arm's body, which the lifting from #1663 passes on, so the failure leaves the agent before any later arm is tried.

`P`'s names are bound twice, once for the guard and once for the body. A pattern only reads the value, so binding twice changes nothing; the copying form bound them as often.

The refusal ("native code runs at most 4") and its limit are removed. The two-step design was the stronger form the readiness item named; the choice could also have been written as a number per arm, picked in one pass, but that needs a new kind of expression the choice above does not.

## Tested

- `failures_in_arms::twenty_guards_passing_a_failure_on_run_in_order`: twenty such guards, each after an ordinary guarded arm, on both engines, with a leak check. It holds the order (`p7` meets the guard for length 2 before its own arm), a failure leaving before later arms, the last arm, and `None`. Before the change `corvid build` refused it ("runs at most 4").
- The six earlier tests in `failures_in_arms` pass unchanged.
- `native_ability`'s test of the refusal is now `a_match_with_twenty_guards_passing_a_failure_on_is_native`. The driver's `native_ability` tests: 81 passed.
- `cargo test -p corvid-codegen-cl --test parity`: 520 passed. `cargo test -p corvid-codegen-cl --lib`: 88 passed. `cargo check --workspace --all-targets` is clean.

## Not tested

- Builds on Windows and Linux were not run on this machine (macOS only), so the parity and `native_ability` results above are from macOS. The pull request's CI runs both.
- Nothing under `corvid serve` changes, so no server test was run.
