# 2026-12-02: A compiled run's parallel arms nest under their own agents

**What shipped (native agent nesting NN-2, [proposal](../docs/proposals/native-agent-nesting.md)).**
- **Each arm keeps its own frame stack.** NN-1 nested a compiled run's steps under its agents but skipped parallel arms, which take turns on one native thread. Now each arm's stack (`agent_frames::NativeFrames`) starts from the frames of the code that started the group.
- **It is swapped like the arm's budget observations.** It sits beside them in the arm scheduler (`ArmStacks`) and is in place while the arm runs and while the scheduler polls the arm's call. So a tool call driven outside the arm still nests under the arm's agent.
- **A lifted arm has no frame.** Native code lifts an arm whose outage must be caught into an agent of its own. That agent is part of its `parallel:` block, not one the program declares, and the interpreter has none, so it gets no frame. One predicate, `outage_lift::is_lifted_arm`, sits beside the code that names lifted arms.
- **Tests:**
  - a parity test with arms that call agents that call tools requires the same events on both tiers;
  - the native `parallel` and `traces` parity tests pass (9);
  - the runtime's arm scheduler, parallel run and frame tests pass (17).

**Found while building:** the first parity run had a frame per lifted arm (`__corvid_main_arm_…`), which the interpreter never writes.

The observability guide's last native-nesting gap is gone.
