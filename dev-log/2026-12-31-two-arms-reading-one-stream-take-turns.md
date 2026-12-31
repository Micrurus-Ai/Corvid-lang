# Two arms reading one stream take turns

Readiness item 804. A stream handed to two `parallel:` arms, or read by the runs of a `parallel for`, is one stream: the arms share the parent's locals, and a fan-out copies the pointer into each item's environment. The checker accepts it, and the interpreter gives each item to one reader, because its stream holds an async lock across a read.

Native code did not. Arms are coroutines on one thread, switching at each wait. Reading a stream's next item took `&mut` of the native stream across the wait for that item, so a second arm could take a second `&mut` while the first was suspended. With a stream whose items wait, the built program aborted in the arm scheduler ("an arm is resumed with the answer to the future it suspended on").

## What changed

- **A stream object now carries its turn**, a `tokio` mutex beside the stream in an `UnsafeCell`. A read takes the turn before it borrows the stream and holds it until the item is read, so only one `&mut` exists at a time.
- **A reader that finds the turn taken waits through the arm scheduler** (`arm_scheduler::wait`), as an arm waits for anything else, and the other arms run meanwhile.
- **A reader waiting for the turn keeps its own deadline.** The wait runs inside `outage::within_deadline`, so a reader in `try ... timeout` whose time runs out while it waits has timed out, an outage its `try` catches, and never reads the stream. Found in review: before, the wait ignored the deadline, and the late reader went on to take an item after its time.
- **A reader off an arm that finds the turn taken stops the program by name**: "a stream was read while it was already being read, and nothing could finish that read first; read a stream in one place at a time". It is `fail_stop`, a fault of the program, not an outage a `try` would catch. The code that starts arms is blocked until they join, so no program is known to reach it.
- **Not covered: a streaming agent's body that reads its own stream.** The body runs as an arm, so if it is handed its own stream, through a list for example, it waits for the turn its own read holds, for ever. Desktop found it in review. It is filed as readiness item 808, to be stopped by name.

Desktop asked for the fix in the native runtime rather than a checker refusal: the checker cannot see every alias, and refusing what compiles today would need a warning period. Desktop files the checker warning separately.

## Found on the way, and fixed

**A `parallel:` block and a `parallel for` calling the same agent shared one plan.** Code generation keyed each group's plan by the agent its first arm calls, on the reasoning that lifting makes that agent unique. Lifting makes a new agent only when an arm is not already one call with plain locals. In the first version of the test, a block and a fan-out both called `drain(s)`, so the fan-out's one-arm plan replaced the block's and the built program panicked in `ArmGroup::gate`. Two blocks calling the same agents under different arm names would have been given one block's names in the trace. Plans are now keyed by `GroupKey`: the form, and each arm's name with its callee. An arm's worst case is its callee's, so one key always means one plan text. The collection and the lowering compute the key with the same two functions. A span was considered as the key and rejected, because a span names no file.

## Tested

- `parallel::one_stream_read_by_two_arms_gives_each_item_once` and `parallel::one_stream_read_by_a_parallel_for_gives_each_item_once` run on the interpreter and as a built binary under the leak detector, with a stream whose four items each wait on a linked tool. Both give every item once on both engines. With the turn set aside, both built binaries aborted in the arm scheduler.
- `parallel::a_block_and_a_parallel_for_calling_one_agent_keep_their_own_plans` runs on both engines. Before the key change the built binary panicked with "index out of bounds: the len is 1 but the index is 1".
- `parallel::two_arms_taking_one_item_each_take_the_first_two`, the first repro (two arms each taking the first item of a stream whose items never wait), gives 3 on both engines, before the change and after.
- `parallel::a_reader_waiting_its_turn_gives_up_at_its_deadline`: one arm drains a stream whose items take 300 ms, the other reads it inside `try ... timeout 50`. The interpreter gives 39059. Before the deadline fix the built binary gave 26342, because the late reader took an item after its time. With the fix it gives 39059.
- Four unit tests hold the turn decision: free is taken at once, held is waited for only on an arm, released is free again, and the refusal's words.
- The checks run before the push are listed in the pull request.

- **Windows on Arm and WebAssembly have no arm scheduler**, so the first push did not build there (CI's Windows record/replay job). Whether code runs on an arm is now asked through `waiting.rs`, the bridge's one portable way to wait, which answers false where there are no arms, as its `before_tool_call` already does.

## Not tested

- The off-arm refusal is held only by its unit test. No program reaches it today (see above).
- Windows and Linux run these tests in CI, not here. A local check for Windows on Arm could not run: a dependency's C build needs that platform's compiler.
