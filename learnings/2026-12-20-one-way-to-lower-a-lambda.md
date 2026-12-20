# Every lambda is lowered the same way in a built program

A built program no longer has a separate, smaller list of what a lambda over numbers may contain. Every lambda is compiled as a small function of its own, so anything a function can do, a lambda can do. A lambda passed to `map`, `filter`, `any`, `all` or `fold` is written straight into the method's loop, now for text and records as for numbers, so it costs no call per item.
