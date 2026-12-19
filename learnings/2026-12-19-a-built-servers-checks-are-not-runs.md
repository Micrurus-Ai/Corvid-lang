# A built server's checks and probes are not runs

A built server whose program exports its runs to a collector (`traces: export: otlp(...)`) no longer sends one for each `/readyz` probe or for the checks it makes before it listens. The collector receives the runs of requests, and only those. A slow collector no longer slows the server's start or its readiness answers.
