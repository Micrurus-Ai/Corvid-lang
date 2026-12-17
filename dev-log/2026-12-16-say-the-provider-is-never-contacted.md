### Say the provider is never contacted under development sign-in

**Why.** A tester had to write `provider google` in a program that never uses Google, to try approvals on their own computer (readiness item 155). The decision, in the proposal "Approvals a developer can try and test", is to add no new kind of identity, and to tell the developer.

**What changed.** The help that shows the smallest `identity` block ends: run `corvid serve --dev-sign-in`: "you sign in on a local page, and the provider the block names is never contacted."

**Tested.** `identity_error_shows_a_block` in the driver's tests (2 tests), with the new sentence held for both errors that show the block. On Linux.

**Not tested.** The rest of the workspace's tests locally; CI runs them.

**Both tiers.** A compiler message.
