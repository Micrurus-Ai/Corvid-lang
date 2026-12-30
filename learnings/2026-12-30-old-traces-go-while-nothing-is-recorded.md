# `keep:` holds whether or not a server records

A `traces:` block's `keep: 24 hours` is a promise about the folder, so a server keeps it even while recording is off (`CORVID_TRACE_DISABLE=1`) or goes to a file you name (`CORVID_TRACE_PATH`). `corvid serve` clears the folder at its start and each hour, a built server when it answers requests, at most once an hour. Neither makes a folder to clear.

A replay deletes nothing. See [Observability](../docs/guides/observability.md) and [the release note](../docs/releases/next-old-traces-go-while-nothing-is-recorded.md).
