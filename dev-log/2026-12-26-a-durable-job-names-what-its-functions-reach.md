# A durable job names a prompt's functions by what they reach

Readiness item 346, found with 336. A function given to a prompt in a durable job was named by the hash of its own source alone. So changing a helper it calls left the name unchanged, and a resumed job could read results the old helper gave: two versions of one computation mixed in one conversation.

## What changed

- **A function is named with everything it reaches.** `corvid_ir::function_identity` combines the function's own source hash with the hash of every declaration it reaches, through calls and functions used as values. A function that reaches nothing else keeps its own hash. More than one hash is sorted, joined and hashed again, so the order the helpers are met in does not matter.
- **One walk, two ways in.** `corvid_ir::reached_sources` is the breadth-first walk both engines use. Each declaration's step is a `Reach`: its source hash and the declarations its body names. The interpreter works each step out from the agent as the walk needs it. Native code builds a table of steps once while lowering (`RuntimeFuncs::agent_reach`), so a program with many function values does not walk every body again at each one.
- **Agents the compiler made are looked through.** A lifted arm or a route's handler has no source of its own. The walk follows the declarations it names and adds no hash for it. So the interpreter, which runs the IR before the outage lift, and native code, which runs it after, reach the same set.
- **A declaration used as a value** forwards to the declaration with a call on the interpreter. That call reaches the declaration itself, so `function_identity` gives the same name that native code's `declaration_identity` gives.

## Decided

The own hash stays on each `IrAgent` and lambda, and the combining happens where a function is named. The alternative was to store the combined hash on each agent while lowering. That needs the whole call graph before any agent is finished, and it would put a durable job's naming rule into every agent, used or not. Combining at the point of naming keeps the rule in one place, next to the walk it needs.

Names written by 336's rule are not read as a fallback. 336 has not been released, so no saved job carries them.

## Tested

- `corvid-driver --test a_durable_function_calling_prompt_resumes_on_either_engine` (6). The shared program now has a helper behind both the named function and the lambda. Two new tests each run the program on the interpreter to its answer, then run a copy that differs only in one helper as a built program on the same job. The built program asks its model again from the first turn, and the interpreter then reads the built program's new conversation without asking anything. With the combining turned off, both new tests fail at "asks again"; with it, they pass. The four earlier tests still pass with the helpers in place.
- `corvid-ir --lib source_hash` (5), including a function that reaches nothing keeping its own hash, and a changed helper changing the name.

## Not tested

- A helper from an imported module. Its hash comes from the module's own source by the same lowering, but no test changes one.
- A recursive helper. The walk keeps a set of what it has seen, so a cycle ends, but no test runs one.
