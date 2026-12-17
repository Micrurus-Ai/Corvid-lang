### A merge publishes the playground

**Why.** The playground was published by hand, so a merged change to it was not live until someone started the workflow. The owner decided on 2026-12-16 that merging makes it live.

**What this change does.** The publishing workflow also starts on a push to `main` that changes the playground: its page, the checker's bindings, the examples, or the scripts that build and check it. It can still be started by hand. Nothing else starts it: not a pull request, a schedule or a release, so what is live was always merged. It builds from that commit and runs the same checks, in a browser too, before anything is published, as before.

**Decided.** The checker in the playground is built from the whole compiler, and a change elsewhere in the compiler does not publish. Publishing on every compiler change would run a forty-five minute job on most merges; the playground follows the compiler at the next change to the playground, or when the workflow is started by hand.

**Tested.** The workflow's own test: it starts on a push to `main` limited to the playground's paths or by hand, and on nothing else; only the deploy job may publish; what is published was built and checked first. Seven tests pass.

**Not tested.** A publish started by a merge: the first is the merge of this change, which publishes what is on `main`, the page that is live now.
