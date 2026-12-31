# A body cut short runs no handler

## Fixed

**`corvid serve` never runs a handler on part of a request's body.** A client that declared between 2 and 8 MiB and closed before sending it all had what arrived handed to a `body Bytes` route as if it were the whole. Such a request is now refused, as it already was for a shorter body.
