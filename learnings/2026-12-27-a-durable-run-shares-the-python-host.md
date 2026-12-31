# A durable run shares the server's Python

An action asked with `Prefer: respond-async` runs as a durable run. On `corvid serve` and on a built server alike, it calls the same Python as the routes, so a module that keeps state (a counter, a cache, a loaded model) holds one copy for both.

A worker started with `corvid jobs run` is its own process with its own Python, on both engines.
