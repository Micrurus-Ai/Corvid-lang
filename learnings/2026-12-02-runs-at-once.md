# 2026-12-02: declare how many durable runs work at once

A program with a durable action declares how many of its runs may be busy at once, beside how long their results are kept:

```corvid
server app:
    runs kept: 168 hours
    runs at once: 4
```

- The count is a whole number from 1 to 256 (`E0731` otherwise). There is no default, because it is a load and cost choice. `corvid serve` refuses to start without it and names the line to add.
- Declare it once for the program. Two servers that declare different counts refuse to start.
- A run waiting on its provider holds no slot. A run waiting for a slot reads `queued`.
