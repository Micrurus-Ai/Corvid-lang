# A built server that is killed and restarted at once records its cut-off calls as stopped

When a server stops before a call answers, the person's record of the call says it was stopped. When the server is killed instead, the next server started on the same data directory records it as stopped.

A server built with `corvid build --target=server` used to have a helper process hold the lock that says the server is alive. When the server was killed, the helper let go a moment later. A server restarted within that moment, as a supervisor may do on a busy machine, took the killed server for a live one, and the call's record said `pending` for that whole run.

The built server now holds that lock itself, as `corvid serve` does, so the lock ends the instant the server does. Nothing in how you build or run a server changes. A built server now also depends on the `getrandom` crate, which it uses to name its start.
