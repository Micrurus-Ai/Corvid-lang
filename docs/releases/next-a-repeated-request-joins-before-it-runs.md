# A request asked again while it waits joins before it runs

This page is the record the next release's notes copy. It is not a release's notes by itself.

## Fixed, and what a correct program does changes

**The same request asked again while its approval waits no longer runs before it joins, on `corvid serve`.** The same request is the same route or action, the same input and the same person, in the same tenant.

- **Before:** the second request ran its handler from the start. A table write, a message, a model call or a charge before the `approve` happened a second time, and only then did the request find the first one waiting and join it.
- **Now:** the server sees that the same request waits before it runs anything, and answers `202` with that approval at once. Nothing the handler would have done before the `approve` happens again, and the reviewer still sees the request was asked again.
- A request that, run again, would not have reached the `approve` (because its own first write was already there, say) used to get that other answer. It now gets the waiting approval's `202`, which is what the person asked for.

**What to do:** nothing. A program that wrote before an approval now writes once when a person presses the button twice.

## What did not change

Two of the same request sent at the same moment, before either is waiting, still both run, and the second joins at the `approve`. A server built with `corvid build --target=server` still runs the second request up to the `approve` before it joins. Its half is being built.
