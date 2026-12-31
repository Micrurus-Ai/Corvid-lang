# A trace that cannot be written says so

## Fixed

- **A run that cannot be recorded says so on standard error,** once: `corvid: warning: nothing is recorded: the trace ... cannot be written`. It ran and said nothing, whether the file was named by `CORVID_TRACE_PATH` or was in the program's own trace folder, on a read-only disk for example. A disk that fills up while a program runs is said too. The program goes on, as before. **What to do:** if you see the line and need the record, name a file or a folder the program may write to; to record nothing, set `CORVID_TRACE_DISABLE=1`.
