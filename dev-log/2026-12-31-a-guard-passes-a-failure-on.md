# A guard passes a failure on with `?` in native code

Readiness 784 and 790. Native code refused `Some(t) if parsed(t)? > 1 -> ...`, while the interpreter ran it. #1663 made `?` in an arm's body run: the arm is lifted into a function returning `Ok(arm)`, and one `?` on the `match` passes the failure on. A guard's `?` could not take that path, because the guard decides which arm runs.

## What changed

Each guard holding `?` moves into its arm (`outage_lift::move_failing_guards_into_their_arms`):

```
match found:                          match found:
    P if g -> b                 =>        P -> (match g:
    rest...                                        true -> b
                                                   _ -> match found: rest...)
                                          rest...
```

The guard runs where it ran: when `P` matched and no arm before it did. If it holds, `b` runs. If it does not, the later arms are tried on the same value, as before. If it fails, the failure leaves the agent before any later arm is tried. The `?` now stands in an arm's body, which #1663's lifting passes on. The later arms stay in the outer `match` too, for a value `P` does not match. Guards move from the last to the first, so the arms each one copies have no failing guard left.

`a if c else b` is already a `match` on a `Bool` in the compiler's internal form, so nothing new is lowered.

## A `match` on anything else

Trying the later arms again needs the matched value. For a name, that is reading it again; for a call, it would mean calling it twice. So a `match` on anything else is first held in a local the compiler makes, then moved as above:

```
match looked_up(name):          match looked_up(name):
    arms...               =>        matched -> match matched: arms...
```

`looked_up(name)` runs once, as on the interpreter. The local's number comes from `retyped_locals::first_unused_local_among`, which reads every agent, so it clashes with no name in any of them, including the agents the lifting makes. This was readiness 790, filed with 784 and done in the same pull request; the refusal that said to give the value a name first can no longer be reached and is gone.

## At most four such guards in one `match`

The review of this pull request found that each guard moved copies the arms after it, those already moved included, so `n` guards make `2^n - 1` copies; twenty would exhaust memory. Sharing the later arms needs either a branch that cannot run (the compiler's internal form has no such expression) or lifting the shared arms into an agent of their own. Neither fits this slice. So a `match` with more than four such guards (fifteen copies) is left as it is and refused by name: "a `match` on `Option<String>` with 5 arms whose guards pass a failure on with `?`, where native code runs at most 4". The widening is readiness 798.

## Tested

On macOS:
- New parity test `a_failure_passed_on_in_a_guard_ends_its_agent`, which compares the interpreter with a built binary and counts allocations. It covers:
  - a guard that holds;
  - one that does not, falling through to a second guard that holds;
  - both not holding;
  - a guard that fails and ends the agent;
  - `None`.
  It was refused before the change.
- `a_library_passes_a_failure_on_from_a_match_arm` now also calls a built library whose guard holds, does not hold, and fails, against `corvid run`. The library build was refused before.
- New parity test `a_failure_passed_on_in_a_guard_of_a_match_on_a_call_ends_its_agent`, whose scrutinee is a call: a guard that holds, one that does not, one that fails, and `None`. It was refused before.
- The driver's refusal test now uses an arm that holds a `match` on a list, which native code still refuses. The driver's library tests (381), the other arm parity tests and `match_refusal_words` pass, and `cargo check --workspace --all-targets` is clean.

- `a_match_with_too_many_guards_passing_a_failure_on_is_refused_by_name` (driver): four such guards build, and five are refused with the words above.

## Not tested

Windows and Linux, which CI runs.
