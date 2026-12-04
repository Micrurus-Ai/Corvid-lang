# 2026-12-04: Hold one durable action to fewer runs at once

A server's `runs at once: 4` is shared by every durable action. To stop one heavy action from taking every slot, give it its own count among its first lines:

```corvid
action summarize_archive(folder: String) -> ArchiveReport requires role("staff"):
    runs at once: 1
    assistants: confirm "Summarize every document in the folder"
    return summarize_all(folder)
```

Its second run waits `queued` while other actions keep running. The count is from 1 to the server's own. `corvid serve` refuses it on an action that does not run as a durable job.
