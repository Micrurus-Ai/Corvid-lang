# 2026-12-02: A compiled run nests its steps under the agents that took them

**What shipped (native agent nesting NN-1, [proposal](../docs/proposals/native-agent-nesting.md)).**
- **The gap:** an interpreted run's trace nests each step under the agent that took it; a compiled run's trace had every step directly under the run.
- **Enter and leave:** compiled agents now call `corvid_agent_enter` at the start of their body and `corvid_agent_leave` on every return. That covers `?` and outage unwinding, which return through the same helpers. Leave reports `ok: false` when an outage is unwinding.
- **Same rule on both tiers:** frames sit on a thread-local stack, and the tracer reads it when there is no task-local frame, with the same lazy rule as the interpreter. A helper that records nothing never appears, and an agent appears only once it records a step.
- **The entry agent stands for the run,** as on the interpreter. It holds a frame, but writes no start or finish of its own.
- **No cost without a trace:** both calls do nothing when the run records no trace.
- **Not inside parallel arms yet (NN-2, on the roadmap):** both calls also do nothing inside a parallel arm, so arms interleaving on one thread cannot corrupt the stack.
- **Tests:** a parity test runs one program on both tiers and requires the same `AgentStarted`, `AgentFinished` and tool events, in the same order. The program covers a nested tool call, a pure helper that does not appear, and an agent an outage ends (`ok: false`). The 317 native parity, record and replay tests, the differential verifier's 26 and the runtime's 627 pass. The replay test's normalizer learned the two event kinds.

**Found while building:** the first parity run showed an extra `main` frame natively. The interpreter's entry agent is the run itself. The fix is the root rule above, not a special case for the name `main`.
