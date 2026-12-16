# A lambda that passes a held list to an agent no longer stops a built binary

2026-12-16

A built binary stopped with "corvid_release on already-freed allocation" when a lambda held a list and passed it to an agent on each call, as in `[1, 2, 3].map(fn (n) -> pick(n, xs))`. The interpreter was always right. The binary now keeps the list for every call and releases it once.

Nothing changes in how a program is written.
