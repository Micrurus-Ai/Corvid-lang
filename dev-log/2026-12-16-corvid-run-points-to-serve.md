### `corvid run` in a program with a server says `corvid serve` runs it

**Why.** The AI tester on 0.2.4 ran `corvid run` in its help-desk project. The answer was "multiple agents declared; pick one with --agent" and a list of about two hundred names: its own agents, the compiler's `__route__GET___`, and every function of `std:ui`. It did not say the program has a server (issue #678, readiness item 152).

**What this change does.**
- The message says first that the program declares a server and `corvid serve` runs it, then how to run one agent by itself.
- The names it offers, here and for an agent name that does not exist, are the agents the program's own file declares. Agents of an imported module and the ones the compiler makes for routes and `live` declarations are left out. Any agent can still be named with `--agent`.
- `corvid_ir::lower::is_synthetic_agent_name` sits beside the two functions that make those names, so there is one place that knows them.

**Tested.** Two new tests in the driver hold the whole message, with a server and `std:ui` imported, and with two agents and no server; the driver's other run tests pass (25 in all). The old message cannot pass the new tests, since they compare the full text; I did not run them against the old code.

**Not tested.** The command by hand through the CLI. Native builds give their own message for the same case (`multiple agents declared and none is named main`), which still lists every agent; filed below.

**Filed.** The native build's message for several agents and no `main` lists every agent the same way. It is reached by `corvid build`, not `corvid run`, and belongs with this fix's follow-up.
