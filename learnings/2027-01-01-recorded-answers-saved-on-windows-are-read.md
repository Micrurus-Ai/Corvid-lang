# Recorded answers on Windows

Save `answers/<prompt>.jsonl` as UTF-8, with or without a byte order mark. `>` in Windows PowerShell saves UTF-16, which is refused with what to do; `Set-Content -Encoding utf8` is right.
