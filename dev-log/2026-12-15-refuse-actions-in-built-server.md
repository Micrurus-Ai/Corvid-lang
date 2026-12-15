### A built server refuses a program with actions, by name

**Found.** `corvid serve` answers `POST /actions/<name>` for every `action`, with or without a `server` block. `corvid build --target=server` ignored actions: the program built, and the server answered 404 for an action's path. A program with actions and no routes ran its entry agent for every `GET` instead. Both are a silent weakening, since one program behaved differently under the two servers and nothing said so. The project board has eight actions, so it was affected.

**What changed.**
- `runner_routes` adds one refusal for each action: "action `ping`: `POST /actions/ping` runs under `corvid serve` only for now".
- The driver now judges a server build of a program with actions even when it has no routes, so the entry-agent fallback is never built for it.
- The refusals are `E1002` diagnostics like a refused route's, and the hint reads "serve it with `corvid serve`, which runs every route and action".

**Narrowing, and its widening.** This is a refusal until a built server serves actions. That work is designed in [native callers](../docs/proposals/native-callers.md), "Actions in a built server (NC-4)", and listed on the roadmap under "A built server runs no signed-in route, approval or action". This change was separated from NC-4a (pull request #445) so the refusal could land first.

**Proof.** `crates/corvid-cli/tests/native_routes.rs`: a program with two actions and a route, and a program with one action and no `server` block, both fail to build. Each action is named, and no server binary is written.
