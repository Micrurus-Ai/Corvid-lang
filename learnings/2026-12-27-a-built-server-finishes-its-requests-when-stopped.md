# A built server finishes its requests when it is stopped

A server built with `corvid build --target=server` that is stopped with SIGTERM or Ctrl-C now finishes the requests it is answering before it stops, as `corvid serve` does. Before, it did that only when told to keep nothing (`CORVID_SERVE_STATE=memory`); with a data directory, a deploy that stopped it cut off every request in flight.

Both servers give those requests 30 seconds and say so in the same words:

```console
corvid server: draining active requests
corvid server: 30-second drain deadline expired
```

The second line appears only when a request is still running at the deadline. That request gets no answer, and the server exits with status 0. Its record still says `pending` after the server starts again, on both servers. That is being fixed (readiness 424).

One thing differs: a built server also ends a handler after `CORVID_HANDLER_TIMEOUT_MS`, 30 seconds unless set, and `corvid serve` has no such limit (readiness 412).
