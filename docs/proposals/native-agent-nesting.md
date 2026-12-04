# Native runs nest their steps under the agents that took them

**Status:** built 2026-12-02 (NN-1 and NN-2; see "As built"). No grammar change.
**Owner:** backend (Claude Code, Windows session).
**Roadmap:** "L1b-native. Agent nesting in compiled native code" under lineage from real runs in [backend-ai-roadmap](../backend-ai-roadmap.md); parent [lineage from runs](lineage-from-runs.md).

## The problem

An interpreted run's trace says which agent each step ran in: `checkout` → `charge_card` → the tool call. A compiled run's trace has the same steps directly under the run, so `corvid trace lineage`, `corvid observe` and the OpenTelemetry export show a flat list for a native binary and a tree for the same program interpreted. A developer comparing the two, or reading a production run, loses the one thing the timeline is for: what called what.

The interpreter records agents lazily (`agent_frames`). Entering an agent pushes a frame that writes nothing. The first traced event inside it writes `AgentStarted` for every pending frame, outermost first. Leaving writes `AgentFinished` only if the start was written. A pure helper costs a push and a pop and never appears. Frames live in a tokio task-local, so concurrent work keeps its own.

## The design

Native code keeps the same frames, with the same lazy rule, so both tiers write the same events:

1. **Enter and leave.** A compiled agent calls `corvid_agent_enter(name)` in its prologue and `corvid_agent_leave()` on every way out. Every way out goes through the two return helpers (`emit_function_return`, `emit_function_return_void`), and an outage unwinds by ordinary returns, so the leave call goes there. `ok` is false when an outage is unwinding at the leave, which is what an interpreted agent's error is. Both calls do nothing when the run records no trace.
2. **Where the frames live.** A native thread keeps its frame stack in a thread-local. The tracer's "write pending starts" asks the task-local first, as now, and the native stack when there is none. A call's future runs on the native thread through `wait`, so its events see the native stack directly.
3. **Parallel arms.** Native arms take turns on one thread, so each arm keeps its own frame stack, swapped in and out with its deadlines and held outage (`ArmSlots`). An arm starts from its parent's frames. Before a group starts, pending starts are written, as the interpreter does before handing arms buffered tracers, so no arm's buffer holds an ancestor's start. A future the scheduler drives for an arm is wrapped in the arm's frames (`CURRENT.scope`), so its events nest under the arm's agent, not the parent's.
4. **Cost.** With tracing off, enter and leave are one check of a flag. With tracing on, a pure helper costs a push and a pop and writes nothing, as on the interpreter.

## Alternatives considered

- **Write `AgentStarted` and `AgentFinished` for every native call.** Simpler, but in Corvid every function is an agent, so a run would be buried under helpers that touch nothing, and the two tiers' traces would differ again.
- **Record nesting from the call graph after the run.** The trace does not say which call a step came from, and a recursive or repeated call cannot be told apart afterwards.
- **One thread-local stack shared by arms.** Arms interleave on one thread, so their pushes and pops would mix. Swapping per arm is what deadlines already do.

## Across the tiers

- **Backend:** a native run's trace has the same tree as the interpreted run, so `corvid observe`, lineage and the OpenTelemetry export show what called what in production binaries.
- **Frontend:** a screen showing a run's timeline gets the same nesting from either tier.
- **AI:** an assistant reading a run (`corvid observe show --json`) sees which agent took each step, native or not.

## Slices

- [x] NN-1. Built 2026-12-02. Enter and leave in compiled agents; the native frame stack; pending starts from it; parity tests that a native run writes the same `AgentStarted`/`AgentFinished` events as the interpreted one, including a pure helper that does not appear and an agent that ends in an outage (`ok: false`).
- [x] NN-2. Built 2026-12-02. Parallel arms keep their own frames, and futures driven for an arm nest under it; parity tests with arms that call agents.

## Not in scope

- Lambdas: they are not agents on either tier.
- Libraries called by a host: an exported agent is the root of its own run, as now.

## As built (NN-1, 2026-12-02)

- `corvid_agent_enter` is called at the start of every compiled agent's body, and `corvid_agent_leave` by the two return helpers, only while an agent's body is lowered (`RuntimeFuncs::in_agent_body`), so other functions lowered with the same helpers leave no frame.
- The native frame stack is a thread-local in `agent_frames`; the tracer's pending starts read it when there is no task-local frame.
- **The run's entry agent is the root.** The first agent entered on an empty stack stands for the run itself, as the interpreter's entry agent does: its frame counts as written, so steps nest under it but it writes no start or finish. Found by the parity test, whose first run had an extra `main` frame.
- Inside a parallel arm, enter and leave do nothing yet (NN-2), so arms cannot corrupt the stack.

## As built (NN-2, 2026-12-02)

- Each arm's frame stack (`agent_frames::NativeFrames`) starts as the frames of the code that started the group and sits beside its budget observations in the arm scheduler's `ArmStacks`, put in place while the arm runs and while its call is polled, so a tool call driven by the scheduler nests under the arm's agent.
- **A lifted arm has no frame.** Native code lifts an arm whose outage must be caught into an agent of its own (`outage_lift`); it is part of its block, not an agent the program declares, and the interpreter has no such agent. `outage_lift::is_lifted_arm` names it beside the code that names it. Found by the parity test, whose first run had a frame per lifted arm.
