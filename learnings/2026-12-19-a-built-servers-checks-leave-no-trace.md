# A built server's checks and probes leave no trace

A built server's traces directory now holds runs alone. The checks it makes before it listens and each `/readyz` probe no longer leave a trace file there, so a server probed every few seconds no longer fills the directory, and `corvid replay` and the trace tools list only runs that served someone.
