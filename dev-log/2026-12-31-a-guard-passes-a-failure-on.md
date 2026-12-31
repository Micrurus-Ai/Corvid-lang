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

## Not tested

Windows and Linux, which CI runs.
