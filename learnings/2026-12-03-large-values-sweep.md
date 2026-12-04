# 2026-12-03: trace cleanup deletes a run's large values too

The `traces:` block's `keep:` cleanup now deletes a run's `.values` directory, which holds its values over 64 KiB, along with its `.jsonl` trace. Leftover `.values` directories from earlier cleanups go too. A trace copied without its `.values` directory is refused with a message naming the missing directory.
