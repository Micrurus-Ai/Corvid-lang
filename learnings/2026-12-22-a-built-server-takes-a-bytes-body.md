# A built server takes a `Bytes` body

A route that declares `body Bytes` now runs on the server `corvid build --target server` makes, not only under `corvid serve`. Its handler gets the request's bytes exactly as they arrived, whatever their media type. That is what a signed webhook such as GitHub's needs.
