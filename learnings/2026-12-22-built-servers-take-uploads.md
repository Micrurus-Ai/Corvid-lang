# A built server takes uploads

A route that takes `body Upload<Format>` now runs on a server made by `corvid build --target server`, as it does under `corvid serve`. The file is read as it arrives, under the route's `@upload` limit and media types, and a request either server refuses gets the same status and words from both. A trace records an upload's name, media type, size and SHA-256, never its content.

```corvid
server notes:
    @upload(max_bytes: 1048576, mime: "text/plain")
    route POST "/notes" body Upload<Text> -> json Receipt:
        return Receipt(body.filename(), body.size())
```

Not built yet: a route that holds uploads on disk (`disk_over_mb`) or takes one behind `@approval` is refused at build by name. Run it under `corvid serve` for now.
