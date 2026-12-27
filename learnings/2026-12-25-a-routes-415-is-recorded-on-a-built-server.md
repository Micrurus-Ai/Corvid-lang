# A route's 415 is recorded on a built server

A form route sent a request in another media type is still answered `415` (`{"error":"unsupported_media_type","detail":"expected application/x-www-form-urlencoded"}`). On a server built with `corvid build --target=server`, it is now refused inside the request's run, as on `corvid serve`. The run ends with a `request.refused` event naming the status and the error code, and the answer names the run in `Corvid-Run`.
