# A call in a built program takes no lock

A built program now runs a call-heavy program much faster.

Each agent a built program declares asks, as it begins and ends, whether its run is writing a trace. That question used to lock the trace writer and clone two shared handles, even when no trace was being written. Now it reads one flag.

`fib(37)` (about 78 million calls) went from 0.55–0.64 s to 0.32–0.34 s. That was 5 runs each, release runtime, Apple silicon, 2026-12-25.

What a program does is unchanged. Nested calls still stop at 10,000 deep, with the same sentence on both engines, and traces still nest each step under the agent that took it.
