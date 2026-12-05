### A `match` takes an untrusted value apart, under the branch rule (tainted methods TM-3)

TM-1 let an untrusted `Bool` decide a branch and refused a dangerous call inside what it chose. A `match` on an untrusted value was left refused, because it chooses what runs in the same way and had no guard yet. This slice gives it one.

**What changed, in the checker (both tiers):**
- A `match` on a `Tainted<T>` reads the value's plain shape, so `Some(page)` and `None` match an untrusted `Option<String>`.
- **Every name a pattern binds out of it is untrusted**, as a field read from it would be.
- **An arm that is untrusted where another is plain gives an untrusted result.** Choosing an arm never drops the taint.
- **The arms are chosen by untrusted data.** A call that needs approval is refused in an arm (`E0119`), as in an `if` on an untrusted `Bool`. A guard on an untrusted part chooses the arm too, even when the subject itself was vouched for.
- An arm that propagates a failure with `?` leaves the agent, so what follows the `match` is treated as chosen by untrusted data, as after an early `return`.

**Decision: the binding rule is the grounded one, reused.** GM-3 taught the pattern binder to wrap what it binds out of a grounded value. The untrusted case adds one flag to the same place, so a pattern on a `Tainted<Grounded<T>>` binds parts that are both.

**Proof:** checker tests bind a part out of an untrusted option and use a method on it; refuse the part, and the result of the `match`, as a dangerous call's argument; refuse a dangerous call in an arm and behind an untrusted guard; and accept a `match` whose result is unused before a payment, and one whose subject is vouched for with `trusted(...)`.
