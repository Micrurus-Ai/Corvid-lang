# The same request sent at the same moment runs once

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed, and what a correct program does changes

**Two of the same request sent at the same moment no longer both run before the approval, on `corvid serve`.** The same request is the same route or action behind `@approval`, the same input and the same person, in the same tenant.

- **Before:** a double click fast enough sent two requests that both started before either was waiting for approval. Both ran their handler, so a table write, a message, a model call or a charge before the `approve` happened twice. Only at the `approve` did the second join the first.
- **Now:** the first request reserves its run when it starts. The second waits for it to end, then joins the approval it reached and is answered `202` with it. The work before the `approve` happens once. If the first ended without needing an approval, the second then runs, as a request sent a moment later would.

**What to do:** nothing.

## What did not change

A server built with `corvid build --target=server` still lets two of the same request sent at the same moment both run up to the `approve`. Its half is being built.
