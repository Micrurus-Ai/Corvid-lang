# A built server answers HEAD on a GET route

A `HEAD` request to a `GET` route now gets the same answer from a built server as from `corvid serve`: the status and headers the `GET` would have, and no body. Health checks and link checkers that send `HEAD` work against a built server.

The route's handler runs for a `HEAD` as it does for a `GET`, on both servers, so a `GET` route should not change anything.
