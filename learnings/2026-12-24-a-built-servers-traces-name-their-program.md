# A built server's traces name their program

A server built with `corvid build --target=server`, and any built program whose `traces:` block records, now names its program in each trace, as `corvid serve` does. `corvid replay <trace>` finds the source without `--source`.

The way from a trace to its program now also holds when part of a path is a link, such as macOS's `/var`, which is `/private/var`.
