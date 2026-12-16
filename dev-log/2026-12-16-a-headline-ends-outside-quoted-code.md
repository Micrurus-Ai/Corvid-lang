### An error's headline ends outside quoted code

**Why.** Three AI testers on 0.2.4 left `requires` off an action and read `[E0056] error: found `` with nothing after it. The headline is the message up to its first colon, and that message quotes a colon as code: "found `:`, expected `requires` ...". The label underneath was whole, so they got by, but the first line a person reads was broken. A fifth tester met the opposite: `Claim.insert` on a numbered table was headed with the name alone, which says nothing (readiness item 172 and part of 191).

**What this change does.** A headline ends at the first colon that is not inside backticks. A headline that would be a single name is not used: the whole message is shown.

**Tested.** A unit test with both messages, an ordinary one and one with no colon; the driver's tests of how an error is drawn and of the error reference pass (16). No test in the repository held either old headline, by search. On Linux.

**Not tested.** Each of the compiler's messages read by eye after the change; only the rule is held. `corvid check` on the two programs by hand.

**Both tiers.** This is how the tool draws an error, not something a program does, so there is no native half.
