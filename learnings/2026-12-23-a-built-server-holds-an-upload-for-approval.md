# A built server holds an upload for approval

A route that takes a file can ask a person before acting on it, and it now builds as a server:

```corvid
server claims:
    @approval(role: "reviewer", risk: "claim", data: "internal", expires_ms: 900000, max_cost_usd: $0.0, irreversible: false)
    @upload(max_mb: 8, mime: "text/plain")
    route POST "/claims" body Upload<Text> -> json Filed requires authenticated:
        approve FileClaim(body)
        return Filed(body.filename(), body.size(), body.bytes().sha256().to_hex())
```

- While the approval waits, the file is kept in `kept_uploads/` in the data directory. The folder is private, and the file's name is random.
- The reviewer sees the file's name, media type, size and SHA-256, never its contents.
- Approving runs the handler on the same bytes. A file that is missing or changed refuses the run with "the file this request was held with is gone or changed", and the approval stays pending.
- The file is deleted once the approval is decided or denied.

`corvid serve` still refuses this route with a data directory. Its half is being built.
