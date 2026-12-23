# A built server lists an assistant's tools

A server built with `corvid build --target=server` now answers an assistant at `POST /mcp` as `corvid serve` does. With the person's session or a grant they made, the assistant can call `initialize` and `ping`, and its `tools/list` gets the actions the source offers with an `assistants:` line. It lists only those the person may call now and, through a grant, only those the grant names. Every refusal is the same on both servers. A tool the person may not call is answered as one that does not exist.

A built server does not run a listed tool through `/mcp` yet. The call is refused with `501` and `assistant_calls_not_built`. Until it runs there, run the call under `corvid serve`, or have the assistant call `POST /actions/<name>` with its grant, which a built server runs for an action the grant and the source both mark `allow`.
