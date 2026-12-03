# 2026-12-02: Parallel branches nest in compiled traces too

A compiled run's `parallel:` branches now show their own agents in the trace, the same tree an interpreted run shows: each branch's steps sit under the agent the branch called, not under the agent around the block. With this, a compiled run's trace nests exactly as an interpreted one does.
