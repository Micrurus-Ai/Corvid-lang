# A Python script acts with a grant

## What it is

The generated Python client took a person's session, so a script could do everything that person could. It now takes `grant=`, the token of a grant the person made with `POST /__delegations`. The script then calls the actions the grant allows and nothing else, until the grant ends or the person revokes it. This is readiness item 505.

## The three tiers

- **Backend:** nothing new. Both servers already check a grant on `POST /actions/<name>`, and the client sends it there.
- **Interface:** the person sees the script's calls in their history, as they see an assistant's, and revokes the grant in the same place.
- **AI:** a script and an assistant are given authority the same way, so an author declares it once, on the action's `assistants:` line.

## Decisions

- **`grant=` on the same client.** A second client class was considered. It would repeat every method, and a script that moves from a session to a grant would change its import and its types. One argument changes instead.
- **A grant or a session, never both.** Which one a call used would be a guess about authority, so giving both is an error.
- **An empty grant is an error.** A missing setting would otherwise make the script call as nobody, and fail later with a less clear message.
- **The token goes over `https`, or to this machine.** This is the rule `corvid act --server` has, written again in Python because the generated file stands alone. A test holds it. On this machine it also goes around any proxy set in the environment, which would read it.
- **The token goes to actions only.** A grant covers actions, and a route does not read it, so a route is called without it. Each generated method says whether it calls an action. The first version went by the address, and an app may declare a route of its own under `/actions/`, which was sent the token. The review of the pull request found it, and a test holds it.
- **An action at `confirm` is refused.** The server answers `403 confirmation_required`. Waiting for the person needs a way to ask and to hear the answer, which the assistant's endpoint has and this client does not.
- **An uncaught refusal says why.** `CorvidHTTPError` read `HTTP 403`. It now adds the server's own words. `status` and `body` are unchanged.

## Tested

On Windows:

- `a_python_script_acts_with_a_grant`: one script against `corvid serve` and a built server, with the same lines printed by both. An allowed action, its typed `Err`, one held for confirmation, one not granted, a route, and all of them again after the grant is revoked.
- In the same file: what is sent where, seen by a server that records it; the addresses and arguments refused; that no message repeats the token. A dead proxy stands in the environment throughout.
- `mypy --strict` and pyright over a caller that uses `grant=`.

## Not tested

- A call over `https` to a real server. Only that the client accepts the address is tested.
- macOS.
