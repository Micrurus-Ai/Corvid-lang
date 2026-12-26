# An irreversible effect says who decides

Status: decided 2026-12-25 for market readiness item 91, and built as a warning (`W0104`). It carries out slice 1 of [who may perform an irreversible effect?](irreversible-effects-and-approval.md) (#867), which chose the rule; this page settles the code, the dates and what counts.

## The gap

An effect declared `reversible: false` says its call cannot be undone. Today that alone asks nobody: approval follows only from `dangerous` on the tool or from the effect's `trust:` tier (`human_required` or `supervisor_required`, error `E0109` at an unapproved call). So this compiles with no warning, and an agent can send the money with nobody asked:

```corvid-fragment
effect send_money:
    reversible: false

tool pay(recipient: String, amount: Decimal) -> String uses send_money

agent refund(recipient: String, amount: Decimal) -> String:
    return pay(recipient, amount)
```

The author may have meant that (a receipt sent after every sale needs nobody waiting), or may have forgotten. The source cannot tell the two apart, and "cannot be undone" was reached by silence.

## The rule

An effect declared `reversible: false` says who may perform it, with a `trust:` line. Any written tier settles it:

```corvid-fragment
effect send_money:
    reversible: false
    trust: human_required        # a person approves each call

effect send_receipt:
    reversible: false
    trust: autonomous            # runs with nobody asked, on purpose

tool pay(recipient: String, amount: Decimal) -> String uses send_money
tool email_receipt(order: String) -> String uses send_receipt

agent refund(recipient: String, amount: Decimal) -> String:
    approve Pay(recipient, amount)
    return pay(recipient, amount)

agent finish_sale(order: String) -> String:
    return email_receipt(order)
```

- `trust: human_required` or `trust: supervisor_required` makes every call need an `approve` before it, through the check that exists: an unapproved call is `E0109`, as an unapproved `dangerous` call is `E0101`.
- `trust: autonomous`, or `autonomous_if_confident(0.95)`, says in source that nobody is asked. A reviewer sees the choice next to the consequence.
- Leaving `trust:` out is warning `W0104` at the effect's name, whether or not anything uses it yet: the next tool to use it is not written yet.

The rule is one function, `irreversible_effect_leaves_trust_unsaid` in `crates/corvid-types/src/effects/trust.rs`. `corvid check`, `corvid build`, `corvid run` and `corvid serve` all run the one checker, so a built program and an interpreted one are judged alike. Nothing changes at run time: an effect that writes a tier is already enforced the same way by both engines.

## Why not the other ways

- **Count every irreversible call as an approval step (as if `trust: human_required` were written).** Safe, but a default the author did not choose: the receipt case would wait for a person, and authors would be pushed to drop `reversible: false` to avoid it, losing what the runtime does with it (a `parallel:` arm past it is never cancelled; replay does not repeat it). It would also change what a correct program does, which [what may change](../stability.md) allows only with the owner's written approval.
- **Warn at an unapproved call instead of at the declaration.** An `approve` at today's one call would silence it, and the next tool written against the effect would inherit the silence. The decision belongs where the consequence is written.
- **A new spelling (`asks: nobody`, `approval: required`).** `trust:` already says exactly this and already drives the approval check; a second spelling would be two ways to say one thing.

## Stability

A program with such an effect compiled with no warning, so the change follows the warning-first rule of [what may change](../stability.md): `W0104` for at least two releases and six months, then an error. The earliest it becomes an error is a release on or after 2027-06-25. It is in `STOPS_COMPILING`, so `corvid upgrade check` lists it. `corvid fmt` does not add a tier: which tier is the author's choice, and inserting `autonomous` would be the silent default this rule removes. Until the author writes one, the effect runs as before, with nobody asked.

## Programs in this repository

Every effect in the repository's own programs, tests and documentation that said `reversible: false` without a tier now writes one: `trust: autonomous` where the program was relying on nobody being asked (a test fixture's write, a composition counterexample, an email in the syntax chapter), and `trust: human_required` on the grammar-drift example whose tool was already `dangerous`. No program changes what it does.

## Not covered, and filed

- **The built-in irreversible effects** (`io_write`, `http_egress_post`, `db_egress_write`) carry no trust tier, so a program that writes a file, posts over HTTP or writes SQL through them is not warned. Choosing their tier is a decision about every program that uses the standard library, and is filed as its own readiness item.
