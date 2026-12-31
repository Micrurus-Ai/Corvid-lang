# A guard passes a failure on with `?` in native code

Readiness 784. Native code refused `Some(t) if parsed(t)? > 1 -> ...`, while the interpreter ran it. #1663 made `?` in an arm's body run: the arm is lifted into a function returning `Ok(arm)`, and one `?` on the `match` passes the failure on. A guard's `?` could not take that path, because the guard decides which arm runs.

## What changed

In a `match` on a name, each guard holding `?` moves into its arm (`outage_lift::move_failing_guards_into_their_arms`):

```
match found:                          match found:
    P if g -> b                 =>        P -> (match g:
    rest...                                        true -> b
                                                   _ -> match found: rest...)
                                          rest...
```

The guard runs where it ran: when `P` matched and no arm before it did. If it holds, `b` runs. If it does not, the later arms are tried on the same value, as before. If it fails, the failure leaves the agent before any later arm is tried. The `?` now stands in an arm's body, which #1663's lifting passes on. The later arms stay in the outer `match` too, for a value `P` does not match. Guards move from the last to the first, so the arms each one copies have no failing guard left.

`a if c else b` is already a `match` on a `Bool` in the compiler's internal form, so nothing new is lowered.

## Why only a `match` on a name

Trying the later arms again needs the matched value. For a name, that is reading it again. For a call, it would mean calling it twice. So a `match` on anything else is still refused, and the refusal now says to give the value a name first. Filed as 790: the compiler makes that name itself.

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
- The driver's refusal test now uses a `match` on a call, with the new words. The other arm parity tests (5) and `match_refusal_words` pass.

## Not tested

Windows and Linux, which CI runs.
