# 2026-12-02: Compiled runs show which agent took each step

A trace of a compiled Corvid binary now nests each step under the agent that took it, as an interpreted run does. `corvid trace lineage`, `corvid observe` and the OpenTelemetry export show the same tree for both.

As on the interpreter, an agent appears only once it records a step, so helpers that only compute never clutter the trace. One gap remains: an agent inside a `parallel:` arm of a compiled run is not nested yet, so its steps appear under the agent around the block.
