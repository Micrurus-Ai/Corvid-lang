# An abandoned `atomic:` block on Postgres is undone, and nothing joins it

When a caller leaves while their request is inside an `atomic:` block, everything the block wrote is undone, and the next request starts clean. Before this fix, on Postgres under `corvid serve`, a later request could write into the abandoned block's transaction. It was answered as made, and lost.

If you served a program that way, read [the release note](../docs/releases/next-a-dropped-atomic-block-holds-nobody-else.md) for who was affected and what to check.
