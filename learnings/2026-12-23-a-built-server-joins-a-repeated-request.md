# A built server joins a repeated request

When a request waits for approval and the same person sends the same request again, the second one joins the first: the reviewer sees one approval, marked asked again. `corvid serve` already did this, and a built server now does too.

The same request means the same route or action, the same person and the same input. A file counts as the same input when its name, type, size and SHA-256 are the same, and a joined request's file is not kept a second time.
