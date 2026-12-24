# `corvid serve` holds an upload for approval

A route that takes a file and asks a person first now starts under `corvid serve` with a data directory, as it builds as a server:

```corvid
server claims:
    @approval(role: "reviewer", risk: "claim", data: "internal", expires_ms: 900000, max_cost_usd: $0.0, irreversible: false)
    @upload(max_mb: 8, mime: "text/plain")
    route POST "/claims" body Upload<Text> -> json Filed requires authenticated:
        approve FileClaim(body)
        return Filed(body.filename(), body.size(), body.bytes().sha256().to_hex())
```

Both servers hold it the same way, through the same code:

- While the approval waits, the file is kept in `kept_uploads/` in the data directory. The folder is private, and the file's name is random.
- The reviewer sees the file's name, media type, size and SHA-256, never its contents or where it is kept.
- Approving runs the handler on the same bytes. A file that is missing or changed refuses the run with "the file this request was held with is gone or changed", and the approval stays pending.
- The file is deleted once the approval is decided, denied or expires.
- The same file sent again while its approval waits joins that approval, and is not kept a second time.

Without a data directory, `corvid serve` keeps approvals in memory, and the file stays with the waiting request until it is decided. A restart loses both.
