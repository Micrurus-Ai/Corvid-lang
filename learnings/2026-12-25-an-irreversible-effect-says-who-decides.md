# An irreversible effect says who decides

An effect declared `reversible: false` says its call cannot be undone. It now also says who may perform it, with a `trust:` line:

```corvid-fragment
effect send_money:
    reversible: false
    trust: human_required

effect send_receipt:
    reversible: false
    trust: autonomous

tool pay(recipient: String, amount: Decimal) -> String uses send_money

agent refund(recipient: String, amount: Decimal) -> String:
    approve Pay(recipient, amount)
    return pay(recipient, amount)
```

- `trust: human_required` or `supervisor_required`: every call needs an `approve` before it (error `E0109` without one).
- `trust: autonomous` (or `autonomous_if_confident(0.95)`): it runs with nobody asked, and the source says so.
- No `trust:` line: warning `W0104` at the effect's name, used or not. It still compiles and runs with nobody asked, as before, and stops compiling in a release on or after 2027-06-25. An `approve` at one call does not silence it: the next tool to use the effect would not have one.

`corvid fmt` does not add a tier, since which one is the author's choice. `corvid upgrade check` lists every effect still missing one.

The built-in irreversible effects of the standard library (file writes, HTTP posts, SQL writes) are not covered yet.
