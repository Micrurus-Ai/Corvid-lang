# A refused redirect is not retried

A connector that declares `retry:` now sends a request again only when trying again could help: a server error, a dropped connection, or a timeout. A redirect the connector's `redirects:` policy forbids is refused once, and the provider sees the request once. Before, each retry was sent and refused again. The run fails with the same words as before.
