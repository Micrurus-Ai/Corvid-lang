# The held-requests store opens at once in two processes

The same request sent twice at once to a built server, on a route that waits for approval, could answer one copy with `500 handler_failed`. Both copies' runners set up the store that keeps held requests at the same moment. The store is now set up by one process at a time, so both copies are answered with the one approval.
