### Propose approvals a developer can try and test

**Why.** Four tester findings are about approvals (readiness items 155, 169, 173, 186). Three need a decision before code, and one of them changes what a correct program does.

**What the proposal decides.**
- *A denied approval can be tested (169):* `assert refund("o1") stops at IssueRefund`. `try` stays unable to catch a denial, so a running program cannot route around a person saying no.
- *Development sign-ins survive a restart (173):* kept in the data directory, read back only when `--dev-sign-in` is given again. An ordinary fix.
- *An identity for one's own computer (155):* no new kind of identity; a sign-in declared in source would ship. The developer is told what to paste and that the provider is not contacted under `--dev-sign-in`.
- *Asking twice (186):* three choices for the owner; recommended, the second identical request joins the one that waits.

**Found on the way.** The earlier proposal for `approvals:` showed `try refund("o1") else "not refunded"` as the way to test a refusal. It never worked and no test held it. Checked on 2026-12-16 by running it: "setup error: approval denied". The page is corrected.

**Tested.** Nothing new runs; this is the design. Today's behaviour under `deny all`, with and without `try`, was run with `corvid test`.

**Not tested.** The new assertion does not exist yet.
